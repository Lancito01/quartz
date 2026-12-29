//! How light what's behind each island is. Windows hands over pictures of the one window that's there, only when it draws
//! itself, so the bar is never in them and nothing happens while nothing changes. They're made into a number at once.

use crate::wallpaper::Desk;
use quartz_core::adaptive::{Judge, Seen, average, light_of};
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    sync::mpsc::{self, Receiver, Sender},
    time::Instant,
};
use windows::{
    Foundation::{TimeSpan, TypedEventHandler},
    Graphics::{
        Capture::{
            Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem,
            GraphicsCaptureSession,
        },
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Foundation::*,
        Graphics::{Direct3D::D3D_DRIVER_TYPE_WARP, Direct3D11::*, Dwm::*, Dxgi::IDXGIDevice},
        System::{
            Com::{COINIT_MULTITHREADED, CoInitializeEx},
            Threading::{GetCurrentProcessId, GetCurrentThreadId},
            WinRT::{
                Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
                Graphics::Capture::IGraphicsCaptureItemInterop,
            },
        },
        UI::{Accessibility::*, HiDpi::*, WindowsAndMessaging::*},
    },
};
use windows_core::{IInspectable, Interface, Result, factory};

/// An island: which one, where it is on the screen, and the monitor it's on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub id: (isize, usize),
    pub rect: RECT,
    pub monitor: RECT,
}

/// What an island has behind it now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shade {
    pub id: (isize, usize),
    /// From 0 to 100, right behind this one. None if that hasn't been seen.
    pub lightness: Option<f32>,
    pub light: bool,
}

enum Command {
    /// The islands, the threshold, and whether those of one bar decide together.
    Look(Vec<Spot>, f32, bool),
    /// The wallpaper is another one.
    Wallpaper,
}

pub struct Behind {
    thread: u32,
    commands: Sender<Command>,
}

impl Drop for Behind {
    fn drop(&mut self) {
        unsafe { _ = PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

/// Messages to the thread itself.
const COMMAND: u32 = WM_APP;
const FRAME: u32 = WM_APP + 1;
const STIR: u32 = WM_APP + 2;

/// How long windows get to settle after something happened to them, in milliseconds.
const SETTLE: u32 = 40;
/// The least time between two pictures of a window that draws itself all the time.
const EVERY: f64 = 0.1;
/// How long a picture may be on its way, before what was seen last counts.
const LATE: f64 = 0.03;
/// How long a whole bar waits for a first picture behind each island, so that it doesn't change twice.
const WAIT: f64 = 0.5;
/// How long a first picture may take before it's asked for again, and how often it is. A window that draws nothing doesn't
/// have to give one.
const FIRST: f64 = 0.3;
const TRIES: u8 = 4;
/// How long a window that moved stays where it is before there's another picture, as what's behind the bar now is only
/// known from before.
const STILL: f64 = 0.15;
/// How soon one window has to follow another, in seconds, for the later one to be judged by what was seen of it before,
/// and only looked at once it stays for `STILL`.
const HURRY: f64 = 0.3;
/// How long the groups of a bar wait for each other, so that those that change together do so at once.
const TOGETHER: f64 = 0.15;
/// How long it's enough to have read all of a window's picture once. Then only what's behind the islands is read.
const WHOLE: f64 = 10.0;
/// How many windows are remembered.
const MOST: usize = 12;
/// How far an island grows or shrinks, in pixels, without anything else being behind it. One with a clock does all the time.
const SLIGHT: i32 = 64;
/// How often something that covers its monitor is looked at.
const PEEK: f64 = 0.25;
/// When one that could be seen through is looked at again: soon at first, as many only fade in, and twice as long each time.
const CLEAR: f64 = 0.1;
/// How often that is until something else happens.
const FADES: u8 = 6;
/// How often it's made sure that the same windows are there, in milliseconds, as not everything that happens is said. That
/// only goes through the list of windows, and takes no pictures.
const SURE: u32 = 250;

impl Behind {
    /// `send` gets every island that has something new to go by.
    pub fn start(
        send: impl Fn(Vec<Shade>) + Send + 'static,
        log: impl Fn(String) + Send + 'static,
    ) -> Option<Self> {
        let (commands, inbox) = mpsc::channel();
        let (ready, started) = mpsc::channel();
        std::thread::Builder::new()
            .name("behind".into())
            .spawn(move || unsafe {
                _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
                _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                // Makes the queue, so that nothing posted from here on gets lost.
                let mut message = MSG::default();
                _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
                _ = ready.send(GetCurrentThreadId());
                match Watcher::new(inbox, send) {
                    Ok(mut watcher) => {
                        if let Err(error) = watcher.run() {
                            log(format!("what's behind the bar can't be seen: {error}"));
                        }
                    }
                    Err(error) => log(format!("what's behind the bar can't be seen: {error}")),
                }
            })
            .ok()?;
        Some(Self {
            thread: started.recv().ok()?,
            commands,
        })
    }

    fn tell(&self, command: Command) {
        if self.commands.send(command).is_ok() {
            unsafe { _ = PostThreadMessageW(self.thread, COMMAND, WPARAM(0), LPARAM(0)) };
        }
    }

    pub fn look(&self, spots: Vec<Spot>, threshold: f32, whole: bool) {
        self.tell(Command::Look(spots, threshold, whole));
    }

    pub fn wallpaper(&self) {
        self.tell(Command::Wallpaper);
    }

    /// Someone who knows says that windows went somewhere.
    pub fn stir(&self) {
        unsafe { _ = PostThreadMessageW(self.thread, STIR, WPARAM(0), LPARAM(0)) };
    }
}

thread_local! {
    /// A look is coming already.
    static STIRRED: Cell<bool> = const { Cell::new(false) };
}

/// A window that came, went or moved. Called on the thread that asked for it.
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
    if !STIRRED.get() && ours() {
        STIRRED.set(true);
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

/// How long one that could be seen through this many times counts as clear.
fn clear_for(tries: u8) -> f64 {
    CLEAR * f64::from(1u32 << tries.clamp(1, FADES).saturating_sub(1))
}

fn size(rect: RECT) -> (usize, usize) {
    let long = |from: i32, to: i32| (to - from).max(0) as usize;
    (long(rect.left, rect.right), long(rect.top, rect.bottom))
}

/// A window that could be behind something.
struct Candidate {
    window: HWND,
    rect: RECT,
    desktop: bool,
}

/// Those that can be seen, from the front to the back, without our own and without ones that only lie over others.
fn candidates() -> Vec<Candidate> {
    let mut all = Vec::new();
    let mut next = unsafe { GetTopWindow(None) };
    while let Ok(window) = next {
        next = unsafe { GetWindow(window, GW_HWNDNEXT) };
        unsafe {
            if !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() {
                continue;
            }
            let more = WINDOW_EX_STYLE(GetWindowLongW(window, GWL_EXSTYLE) as u32);
            if more.contains(WS_EX_TRANSPARENT) {
                continue;
            }
            let mut process = 0;
            GetWindowThreadProcessId(window, Some(&mut process));
            if process == GetCurrentProcessId() {
                continue;
            }
            let mut cloaked = 0u32;
            _ = DwmGetWindowAttribute(
                window,
                DWMWA_CLOAKED,
                (&raw mut cloaked).cast(),
                size_of_val(&cloaked) as u32,
            );
            if cloaked != 0 {
                continue;
            }
            // Without the invisible border around it, as in its pictures.
            let mut rect = RECT::default();
            let bounds = DwmGetWindowAttribute(
                window,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&raw mut rect).cast(),
                size_of_val(&rect) as u32,
            );
            if bounds.is_err() && GetWindowRect(window, &mut rect).is_err() {
                continue;
            }
            let mut class = [0; 16];
            let length = GetClassNameW(window, &mut class).max(0) as usize;
            let class = String::from_utf16_lossy(&class[..length]);
            all.push(Candidate {
                window,
                rect,
                desktop: ["Progman", "WorkerW"].contains(&class.as_str()),
            });
        }
    }
    all
}

/// What's behind an island.
#[derive(Clone, Copy, PartialEq)]
enum Source {
    Desktop,
    /// A window, and where it is.
    Window(isize, RECT),
}

struct Island {
    spot: Spot,
    source: Option<Source>,
    /// Nothing has been seen of the source yet.
    new: bool,
    /// What was last seen of the source. None until something was.
    lightness: Option<f32>,
    /// Since when a first look at the source is awaited.
    asked: f64,
    /// The source before that wasn't there for long.
    hurried: bool,
    judge: Judge,
    /// With the whole bar deciding, what was last sent: the side, and whether with a lightness.
    told: Option<(bool, bool)>,
}

/// Pictures of one window as it draws itself.
struct Capture {
    rect: RECT,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    /// Since when it waits for a first picture. None once there was one.
    asked: Option<f64>,
    /// Since when it's closed, as it's of something that covers its monitor.
    closed: Option<f64>,
    /// When the window last moved, if there was no picture for that yet.
    moved: Option<f64>,
}

impl Drop for Capture {
    fn drop(&mut self) {
        _ = self.session.Close();
        _ = self.pool.Close();
    }
}

struct Graphics {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    shared: IDirect3DDevice,
}

struct Watcher<F> {
    inbox: Receiver<Command>,
    send: F,
    graphics: Graphics,
    started: Instant,
    threshold: f32,
    /// Whether the islands of one bar decide together, and what each bar goes by then.
    whole: bool,
    bars: HashMap<isize, Judge>,
    islands: Vec<Island>,
    captures: HashMap<isize, Capture>,
    /// What was last seen of windows, the latest one last, and when all of it was.
    seen: Vec<(isize, Seen, f64)>,
    desk: Desk,
    /// What isn't sent yet, as other groups may be about to change too, and since when.
    held: Vec<(f64, Shade)>,
    /// How often a first picture of a window was asked for.
    tries: HashMap<isize, u8>,
    /// Windows that can be seen through where an island is: when that was seen, and how often.
    clear: HashMap<((isize, usize), isize), (f64, u8)>,
    /// Those whose movements are listened to, by the process they belong to.
    moves: HashMap<u32, Hook>,
    settle: usize,
    hold: usize,
    again: usize,
    sure: usize,
}

impl<F: Fn(Vec<Shade>)> Watcher<F> {
    fn new(inbox: Receiver<Command>, send: F) -> Result<Self> {
        // In software, as with everything painted here: a graphics card's device takes 50 MB more.
        let (mut device, mut context) = (None, None);
        let graphics = unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let (Some(device), Some(context)) = (device, context) else {
                return Err(E_FAIL.into());
            };
            let shared =
                CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)?.cast()?;
            Graphics {
                device,
                context,
                shared,
            }
        };
        Ok(Self {
            inbox,
            send,
            graphics,
            started: Instant::now(),
            threshold: 50.0,
            whole: false,
            bars: HashMap::new(),
            islands: Vec::new(),
            captures: HashMap::new(),
            seen: Vec::new(),
            desk: Desk::default(),
            held: Vec::new(),
            tries: HashMap::new(),
            clear: HashMap::new(),
            moves: HashMap::new(),
            settle: 0,
            hold: 0,
            again: 0,
            sure: 0,
        })
    }

    fn run(&mut self) -> Result<()> {
        // Every other event would come many times a second while the mouse moves.
        let _hooks = [
            Hook::new(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, 0),
            Hook::new(EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND, 0),
            Hook::new(EVENT_OBJECT_SHOW, EVENT_OBJECT_REORDER, 0),
            Hook::new(EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED, 0),
        ];
        let mut message = MSG::default();
        while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
            match message.message {
                COMMAND => {
                    for command in self.inbox.try_iter().collect::<Vec<_>>() {
                        self.command(command);
                    }
                    unsafe {
                        if self.islands.is_empty() {
                            _ = KillTimer(None, std::mem::take(&mut self.sure));
                        } else if self.sure == 0 {
                            // With others that are due around then, so that the processor wakes up less.
                            self.sure = SetCoalescableTimer(None, 0, SURE, None, SURE / 5);
                        }
                    }
                    self.find()?;
                }
                STIR => unsafe {
                    // Not again while it's running, or a window that's dragged would never settle.
                    if self.settle == 0 {
                        self.settle = SetTimer(None, 0, SETTLE, None);
                    }
                },
                FRAME => {
                    // There can be several of one window.
                    self.frame(message.wParam.0 as isize)?;
                }
                WM_TIMER if message.wParam.0 == self.settle => {
                    unsafe { _ = KillTimer(None, self.settle) };
                    self.settle = 0;
                    STIRRED.set(false);
                    self.find()?;
                }
                WM_TIMER if message.wParam.0 == self.sure => {
                    if self.settle == 0 && self.is_other() {
                        self.find()?;
                    }
                }
                WM_TIMER if message.wParam.0 == self.again => {
                    unsafe { _ = KillTimer(None, self.again) };
                    self.again = 0;
                    self.ask_again();
                    self.find()?;
                }
                WM_TIMER if message.wParam.0 == self.hold => {
                    unsafe { _ = KillTimer(None, self.hold) };
                    self.hold = 0;
                    let islands = self.islands.iter().enumerate();
                    let seen: Vec<usize> = islands
                        .filter_map(|(index, island)| (!island.new).then_some(index))
                        .collect();
                    self.judge(|index| seen.contains(&index));
                }
                _ => unsafe {
                    DispatchMessageW(&message);
                },
            }
        }
        Ok(())
    }

    fn command(&mut self, command: Command) {
        match command {
            Command::Look(spots, threshold, whole) => {
                let switched = whole != std::mem::replace(&mut self.whole, whole);
                let other = threshold != std::mem::replace(&mut self.threshold, threshold);
                let now = self.started.elapsed().as_secs_f64();
                let mut before = std::mem::take(&mut self.islands);
                for spot in spots {
                    let was = before.iter().position(|island| island.spot.id == spot.id);
                    self.islands.push(match was {
                        Some(at) => {
                            let was = before.swap_remove(at);
                            let (a, b) = (was.spot.rect, spot.rect);
                            let far = [a.left - b.left, a.right - b.right];
                            let other = (a.top, a.bottom) != (b.top, b.bottom)
                                || far.iter().any(|far| far.abs() > SLIGHT);
                            // Another part of the window is behind it now, which nobody draws for that.
                            if other && let Some(Source::Window(window, _)) = was.source {
                                self.captures.remove(&window);
                            }
                            let new = was.new || other;
                            Island { spot, new, ..was }
                        }
                        None => Island {
                            spot,
                            source: None,
                            new: true,
                            lightness: None,
                            asked: now,
                            hurried: false,
                            judge: Judge::default(),
                            told: None,
                        },
                    });
                }
                self.bars
                    .retain(|bar, _| self.islands.iter().any(|island| island.spot.id.0 == *bar));
                if switched {
                    self.bars.clear();
                    self.held.clear();
                    for island in &mut self.islands {
                        (island.judge, island.told) = (Judge::default(), None);
                    }
                }
                if other || switched {
                    let islands = self.islands.iter_mut().enumerate();
                    let seen: Vec<usize> = islands
                        .filter(|(_, island)| island.lightness.is_some())
                        .map(|(index, island)| {
                            // Whoever sets it wants to see it now.
                            island.new = true;
                            index
                        })
                        .collect();
                    self.judge(|index| seen.contains(&index));
                }
            }
            Command::Wallpaper => {
                self.desk.forget();
                let now = self.started.elapsed().as_secs_f64();
                for island in &mut self.islands {
                    if island.source == Some(Source::Desktop) {
                        (island.source, island.lightness, island.asked) = (None, None, now);
                    }
                }
            }
        }
    }

    /// What's behind an island, among all windows from the front to the back.
    fn source(&self, all: &[Candidate], spot: &Spot, now: f64) -> Source {
        let rect = spot.rect;
        let middle = POINT {
            x: (rect.left + rect.right) / 2,
            y: (rect.top + rect.bottom) / 2,
        };
        let there = all.iter().find(|one| {
            (one.rect.left..one.rect.right).contains(&middle.x)
                && (one.rect.top..one.rect.bottom).contains(&middle.y)
                && self
                    .clear
                    .get(&(spot.id, one.window.0 as isize))
                    .is_none_or(|(at, tries)| now >= at + clear_for(*tries))
        });
        match there {
            Some(one) if !one.desktop => Source::Window(one.window.0 as isize, one.rect),
            _ => Source::Desktop,
        }
    }

    /// Whether something else is behind an island than was found last, or there are no pictures of it.
    fn is_other(&self) -> bool {
        let all = candidates();
        self.islands.iter().any(|island| {
            // One that was seen through is looked at again when that's due, and not for this.
            let source = self.source(&all, &island.spot, f64::NEG_INFINITY);
            let missing = matches!(source, Source::Window(window, _)
                if !self.captures.contains_key(&window)
                    && self.tries.get(&window).copied().unwrap_or_default() < TRIES);
            missing || island.source != Some(source)
        })
    }

    /// Looks up what's behind each island, and starts and stops the pictures for that.
    fn find(&mut self) -> Result<()> {
        let all = candidates();
        self.clear
            .retain(|(_, window), _| all.iter().any(|other| other.window.0 as isize == *window));
        self.seen
            .retain(|(window, ..)| unsafe { IsWindow(Some(HWND(*window as *mut _))) }.as_bool());
        let (mut desktops, mut known) = (Vec::new(), Vec::new());
        let now = self.started.elapsed().as_secs_f64();
        let sources: Vec<Source> = self
            .islands
            .iter()
            .map(|island| self.source(&all, &island.spot, now))
            .collect();
        for ((index, island), source) in self.islands.iter_mut().enumerate().zip(sources) {
            let rect = island.spot.rect;
            let window = |source| match source {
                Some(Source::Window(window, _)) => Some(window),
                _ => None,
            };
            if island.source.is_none() || window(island.source) != window(Some(source)) {
                island.hurried = island.source.is_some() && now < island.asked + HURRY;
                (island.new, island.lightness, island.asked) = (true, None, now);
                // Pictures of it that go on already may not bring another.
                if let Some(window) = window(Some(source)) {
                    self.captures.remove(&window);
                    self.tries.remove(&window);
                }
            } else if island.source != Some(source) {
                // It moved, so another part of it is there.
                island.new = true;
            }
            // What was seen of it before tells at once, and the next picture puts it right.
            if island.source != Some(source)
                && let Source::Window(window, at) = source
                && let Some((_, seen, _)) = self.seen.iter().find(|(other, ..)| *other == window)
                && seen.size() == size(at)
                && let Some(lightness) = seen.light(
                    (rect.left - at.left, rect.top - at.top),
                    (rect.right - at.left, rect.bottom - at.top),
                )
            {
                island.lightness = Some(lightness);
                known.push(index);
            }
            if source == Source::Desktop && island.source != Some(source) {
                desktops.push(index);
            }
            island.source = Some(source);
        }
        desktops.retain(|index| {
            let Spot { rect, monitor, .. } = self.islands[*index].spot;
            let lightness = self.desk.lightness(monitor, rect).ok();
            self.islands[*index].lightness = lightness.or(self.islands[*index].lightness);
            lightness.is_some()
        });
        if !known.is_empty() || !desktops.is_empty() {
            self.judge(|index| known.contains(&index) || desktops.contains(&index));
            // It may have changed since, so the next picture counts at once too.
            for index in known {
                self.islands[index].new = true;
            }
        }

        // Pictures go on while a window moves, or there would be none until it stops. After that they start again, as it
        // doesn't have to draw itself for that.
        let sources: HashMap<isize, RECT> = self
            .islands
            .iter()
            .filter_map(|island| match island.source {
                Some(Source::Window(window, rect)) => Some((window, rect)),
                _ => None,
            })
            .collect();
        self.captures.retain(|window, capture| {
            let Some(rect) = sources
                .get(window)
                .filter(|rect| size(**rect) == size(capture.rect))
            else {
                return false;
            };
            if capture.rect != *rect {
                (capture.rect, capture.moved) = (*rect, Some(now));
            }
            true
        });
        for (window, rect) in &sources {
            if !self.captures.contains_key(window) && !self.can_wait(*window, now) {
                match self.capture(*window, *rect, now) {
                    Ok(capture) => _ = self.captures.insert(*window, capture),
                    // One that's only just coming can't be taken yet, and is tried again.
                    Err(_) => *self.tries.entry(*window).or_default() += 1,
                }
            }
        }
        let process = |window: &isize| {
            let mut process = 0;
            unsafe { GetWindowThreadProcessId(HWND(*window as *mut _), Some(&mut process)) };
            process
        };
        let processes: HashSet<u32> = sources.keys().map(process).collect();
        self.moves.retain(|process, _| processes.contains(process));
        for process in processes {
            self.moves.entry(process).or_insert_with(|| {
                Hook::new(
                    EVENT_OBJECT_LOCATIONCHANGE,
                    EVENT_OBJECT_LOCATIONCHANGE,
                    process,
                )
            });
        }
        self.tries.retain(|window, _| sources.contains_key(window));
        self.come_back(now);
        // Groups may have gone or changed their widths, or one may never get a picture.
        if self.whole {
            self.judge(|_| false);
        }
        Ok(())
    }

    /// Whether what was seen of a window before is enough for now, as windows are switched quickly.
    fn can_wait(&self, window: isize, now: f64) -> bool {
        let mut over = self.islands.iter().filter(
            |island| matches!(island.source, Some(Source::Window(other, _)) if other == window),
        );
        over.all(|island| {
            island.hurried && island.lightness.is_some() && now < island.asked + STILL
        })
    }

    /// Has it look again at what doesn't say anything by itself.
    fn come_back(&mut self, now: f64) {
        let tries = |window: &isize| self.tries.get(window).copied().unwrap_or_default();
        let captures = self.captures.iter().filter_map(|(window, capture)| {
            let first = capture.asked.filter(|_| tries(window) < TRIES);
            let first = first.map(|asked| asked + FIRST);
            let moved = capture.moved.map(|moved| moved + STILL);
            first
                .or(moved)
                .or(capture.closed.map(|closed| closed + PEEK))
        });
        // One that stays clear is only looked at again when something else happens.
        let clear = self.clear.values().filter(|(_, tries)| *tries < FADES);
        let clear = clear.map(|(at, tries)| at + clear_for(*tries));
        let hurried = self.islands.iter().filter(|island| {
            matches!(island.source, Some(Source::Window(window, _)) if self.can_wait(window, now))
        });
        let hurried = hurried.map(|island| island.asked + STILL);
        let all = captures.chain(clear).chain(hurried);
        let Some(due) = all.min_by(f64::total_cmp) else {
            return;
        };
        unsafe {
            if self.again != 0 {
                _ = KillTimer(None, self.again);
            }
            let wait = ((due - now).max(0.0) * 1000.0) as u32 + 10;
            self.again = SetTimer(None, 0, wait, None);
        }
    }

    /// Lets go of pictures that don't come, for `find` to ask for them anew.
    fn ask_again(&mut self) {
        let now = self.started.elapsed().as_secs_f64();
        let tries = &mut self.tries;
        self.captures.retain(|window, capture| {
            if capture.closed.is_some_and(|closed| now >= closed + PEEK)
                || capture.moved.is_some_and(|moved| now >= moved + STILL)
            {
                return false;
            }
            let tried = tries.entry(*window).or_default();
            let late = capture.asked.is_some_and(|asked| now >= asked + FIRST);
            if late && *tried < TRIES {
                *tried += 1;
                return false;
            }
            true
        });
    }

    fn capture(&self, window: isize, rect: RECT, now: f64) -> Result<Capture> {
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        let item: GraphicsCaptureItem = unsafe { interop.CreateForWindow(HWND(window as *mut _))? };
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &self.graphics.shared,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            1,
            SizeInt32 {
                Width: (rect.right - rect.left).max(1),
                Height: (rect.bottom - rect.top).max(1),
            },
        )?;
        let thread = unsafe { GetCurrentThreadId() };
        pool.FrameArrived(
            &TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(move |_, _| {
                unsafe {
                    _ = PostThreadMessageW(thread, FRAME, WPARAM(window as usize), LPARAM(0))
                };
                Ok(())
            }),
        )?;
        let session = pool.CreateCaptureSession(&item)?;
        // Older versions of Windows have neither. There, every picture comes, and there's a border around the window.
        _ = session.SetMinUpdateInterval(TimeSpan {
            Duration: (EVERY * 1e7) as i64,
        });
        _ = session.SetIsBorderRequired(false);
        _ = session.SetIsCursorCaptureEnabled(false);
        session.StartCapture()?;
        Ok(Capture {
            rect,
            pool,
            session,
            asked: Some(now),
            closed: None,
            moved: None,
        })
    }

    fn frame(&mut self, window: isize) -> Result<()> {
        let now = self.started.elapsed().as_secs_f64();
        let Some(capture) = self.captures.get_mut(&window) else {
            return Ok(());
        };
        // Reading several islands of one picture is one picture.
        let Ok(frame) = capture.pool.TryGetNextFrame() else {
            return Ok(());
        };
        let first = capture.asked.take().is_some();
        self.tries.remove(&window);
        let (rect, mut looks, mut seen_through) = (capture.rect, Vec::new(), false);
        let (width, height) = size(rect);
        let known = self.seen.iter().position(|(other, ..)| *other == window);
        let known = known.map(|at| self.seen.remove(at));
        let known = known.filter(|(_, seen, _)| seen.size() == (width, height));
        // One that covers its monitor is a game or a film, if it isn't just maximized. Pictures of those cost most, and
        // change most, so there's only one now and then.
        let covers = !unsafe { IsZoomed(HWND(window as *mut _)) }.as_bool()
            && self.islands.iter().any(|island| {
                let monitor = island.spot.monitor;
                matches!(island.source, Some(Source::Window(other, _)) if other == window)
                    && rect.left <= monitor.left
                    && rect.top <= monitor.top
                    && rect.right >= monitor.right
                    && rect.bottom >= monitor.bottom
            });
        let old = |(_, _, at): &(isize, Seen, f64)| !covers && now >= at + WHOLE;
        let whole = first && known.as_ref().is_none_or(old);
        let (_, mut seen, mut read) =
            known.unwrap_or_else(|| (window, Seen::new(width, height), now));
        if whole {
            read = now;
            // All of it once, for when it moves. In strips, as a whole picture takes a lot of memory.
            let (width, height) = (width as i32, height as i32);
            for top in (0..height).step_by(BAND) {
                let part = RECT {
                    left: 0,
                    top,
                    right: width,
                    bottom: (top + BAND as i32).min(height),
                };
                _ = self.graphics.read(&frame, part, Seen::STEP, |x, y, pixel| {
                    seen.put(x, y, pixel)
                });
            }
        }
        for (index, island) in self.islands.iter_mut().enumerate() {
            if !matches!(island.source, Some(Source::Window(other, _)) if other == window) {
                continue;
            }
            match self
                .graphics
                .lightness(&frame, rect, island.spot.rect, &mut seen)
            {
                Ok(Some(lightness)) => {
                    island.lightness = Some(lightness);
                    self.clear.remove(&(island.spot.id, window));
                    looks.push(index);
                }
                Ok(None) => {
                    let seen = self.clear.entry((island.spot.id, window)).or_default();
                    *seen = (now, seen.1.saturating_add(1));
                    seen_through = true;
                }
                Err(_) => {}
            }
        }
        _ = frame.Close();
        if self.seen.len() == MOST {
            self.seen.remove(0);
        }
        self.seen.push((window, seen, read));
        let every = if covers { PEEK } else { EVERY };
        for index in &looks {
            let island = &mut self.islands[*index];
            island.judge.drew(now, every);
            if self.whole {
                self.bars
                    .entry(island.spot.id.0)
                    .or_default()
                    .drew(now, every);
            }
        }
        self.judge(|index| looks.contains(&index));
        if covers
            && !looks.is_empty()
            && let Some(capture) = self.captures.get_mut(&window)
        {
            _ = capture.session.Close();
            capture.closed = Some(now);
            self.come_back(now);
        }
        if seen_through { self.find() } else { Ok(()) }
    }

    /// Decides again for some of the islands, by what was last seen behind them. Whole bars are all looked at, and
    /// decide by what's behind all their islands.
    fn judge(&mut self, which: impl Fn(usize) -> bool) {
        let (now, threshold) = (self.started.elapsed().as_secs_f64(), self.threshold);
        let (mut changed, mut due) = (Vec::new(), Vec::new());
        if self.whole {
            let bars: HashSet<isize> = self.islands.iter().map(|island| island.spot.id.0).collect();
            for bar in bars {
                let mut islands: Vec<&mut Island> = self
                    .islands
                    .iter_mut()
                    .filter(|island| island.spot.id.0 == bar)
                    .collect();
                let waits = islands
                    .iter()
                    .filter(|island| island.lightness.is_none() && now < island.asked + WAIT)
                    .map(|island| island.asked + WAIT);
                if let Some(until) = waits.min_by(f64::total_cmp) {
                    due.push(until);
                    continue;
                }
                let Some(lightness) = average(islands.iter().map(|island| {
                    let width = island.spot.rect.right - island.spot.rect.left;
                    (island.lightness, width as f32)
                })) else {
                    continue;
                };
                let new = islands
                    .iter_mut()
                    .fold(false, |new, island| std::mem::take(&mut island.new) | new);
                let judge = self.bars.entry(bar).or_default();
                judge.see(lightness, threshold, new, now);
                due.extend(judge.due().map(|due| due + LATE));
                let light = judge.light == Some(true);
                for island in islands {
                    let told = Some((light, island.lightness.is_some()));
                    if std::mem::replace(&mut island.told, told) != told {
                        changed.push(Shade {
                            id: island.spot.id,
                            lightness: island.lightness,
                            light,
                        });
                    }
                }
            }
        } else {
            for (index, island) in self.islands.iter_mut().enumerate() {
                let Some(lightness) = island.lightness.filter(|_| which(index)) else {
                    continue;
                };
                let new = std::mem::take(&mut island.new);
                if island.judge.see(lightness, threshold, new, now) {
                    changed.push(Shade {
                        id: island.spot.id,
                        lightness: island.lightness,
                        light: island.judge.light == Some(true),
                    });
                }
            }
            // One that's over something else now waits for a picture of that, not for a time.
            let seen = self.islands.iter().filter(|island| !island.new);
            due.extend(seen.filter_map(|island| Some(island.judge.due()? + LATE)));
            let until;
            (changed, until) = self.together(changed, now);
            due.extend(until);
        }
        // What's new can be held back for as long as there may not be another picture.
        if let Some(due) = due.into_iter().min_by(f64::total_cmp) {
            let wait = ((due - now).max(0.0) * 1000.0) as u32 + 10;
            unsafe {
                if self.hold != 0 {
                    _ = KillTimer(None, self.hold);
                }
                self.hold = SetTimer(None, 0, wait, None);
            }
        }
        if !changed.is_empty() {
            (self.send)(changed);
        }
    }
}

impl<F> Watcher<F> {
    /// Keeps what changed until the other groups of that bar know too, if they're about to. Gives what's to be sent now,
    /// and when to look again at the rest.
    fn together(&mut self, changed: Vec<Shade>, now: f64) -> (Vec<Shade>, Option<f64>) {
        for shade in changed {
            let since = self.held.iter().find(|(_, held)| held.id.0 == shade.id.0);
            let since = since.map_or(now, |(since, _)| *since);
            self.held.retain(|(_, held)| held.id != shade.id);
            self.held.push((since, shade));
        }
        let awaited = |bar: isize| {
            self.islands.iter().any(|island| {
                let first = island.lightness.is_none() && now < island.asked + TOGETHER;
                let soon = island.judge.due().is_some_and(|due| due < now + TOGETHER);
                island.spot.id.0 == bar && (first || soon)
            })
        };
        let (held, sent): (Vec<_>, Vec<_>) = std::mem::take(&mut self.held)
            .into_iter()
            .partition(|(since, shade)| now < since + TOGETHER && awaited(shade.id.0));
        self.held = held;
        let until = self.held.iter().map(|(since, _)| since + TOGETHER);
        let until = until.min_by(f64::total_cmp);
        (sent.into_iter().map(|(_, shade)| shade).collect(), until)
    }
}

/// How high the strips are in which a whole picture is read, in pixels.
const BAND: usize = 128;

impl Graphics {
    /// How light the part of a window's picture is that lies behind an island. What it reads for that is remembered.
    fn lightness(
        &self,
        frame: &Direct3D11CaptureFrame,
        window: RECT,
        island: RECT,
        seen: &mut Seen,
    ) -> Result<Option<f32>> {
        /// It doesn't take every pixel.
        const STEP: usize = 4;
        let part = RECT {
            left: island.left - window.left,
            top: island.top - window.top,
            right: island.right - window.left,
            bottom: island.bottom - window.top,
        };
        let mut pixels = Vec::new();
        self.read(frame, part, STEP, |x, y, pixel| {
            seen.put(x, y, pixel);
            pixels.push(pixel);
        })?;
        Ok(light_of(pixels.into_iter()))
    }

    /// Goes through a part of a picture, by the pixels whose places are multiples of `step`.
    fn read(
        &self,
        frame: &Direct3D11CaptureFrame,
        part: RECT,
        step: usize,
        mut each: impl FnMut(usize, usize, [u8; 4]),
    ) -> Result<()> {
        unsafe {
            let picture: ID3D11Texture2D = frame
                .Surface()?
                .cast::<IDirect3DDxgiInterfaceAccess>()?
                .GetInterface()?;
            let mut about = D3D11_TEXTURE2D_DESC::default();
            picture.GetDesc(&mut about);
            let from = D3D11_BOX {
                left: part.left.max(0) as u32,
                top: part.top.max(0) as u32,
                front: 0,
                right: (part.right.max(0) as u32).min(about.Width),
                bottom: (part.bottom.max(0) as u32).min(about.Height),
                back: 1,
            };
            if from.left >= from.right || from.top >= from.bottom {
                return Ok(());
            }
            let (width, height) = (from.right - from.left, from.bottom - from.top);
            let readable = D3D11_TEXTURE2D_DESC {
                Width: width,
                Height: height,
                MipLevels: 1,
                ArraySize: 1,
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
                ..about
            };
            let mut copy = None;
            self.device
                .CreateTexture2D(&readable, None, Some(&mut copy))?;
            let copy = copy.ok_or(windows_core::Error::from(E_FAIL))?;
            self.context
                .CopySubresourceRegion(&copy, 0, 0, 0, 0, &picture, 0, Some(&from));
            let mut open = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut open))?;
            let (left, top) = (from.left as usize, from.top as usize);
            let on = |start: usize| start.next_multiple_of(step);
            for y in (on(top)..from.bottom as usize).step_by(step) {
                let start = open
                    .pData
                    .cast::<u8>()
                    .add((y - top) * open.RowPitch as usize);
                let row = std::slice::from_raw_parts(start, width as usize * 4);
                for x in (on(left)..from.right as usize).step_by(step) {
                    let at = (x - left) * 4;
                    each(x, y, [row[at], row[at + 1], row[at + 2], row[at + 3]]);
                }
            }
            self.context.Unmap(&copy, 0);
            Ok(())
        }
    }
}
