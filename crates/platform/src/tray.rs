//! The icons in the tray, by standing in for it. Programs send them to the first window of the taskbar's class, so a hidden
//! one of ours lies over the real one, reads along and passes everything on, with the real one's answer going back. The real
//! tray so has every icon all the time, and nothing has to be given back: when this ends, however it does, Windows takes the
//! window away and programs find the real one again.
//!
//! Nothing here runs but for the owner: `start` needs a `takeover::Yes`. Tests use classes and messages of their own.

use crate::{image, image::Picture, processes, takeover::Yes};
use quartz_core::tray::{
    Icon, Icons, Trouble,
    wire::{self, Click, Does, Owner, Said},
};
use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::c_void,
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::*,
    Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
    System::{
        Com::{COINIT_MULTITHREADED, CoInitializeEx},
        DataExchange::COPYDATASTRUCT,
        LibraryLoader::GetModuleHandleW,
        Threading::*,
    },
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
        Shell::{SHAllocShared, SHFreeShared, SHLockShared, SHUnlockShared},
        WindowsAndMessaging::*,
    },
};
use windows_core::{BOOL, HSTRING, PCWSTR, Result, w};

/// What's told after each change, at most once in `PAUSE`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Told {
    pub icons: Vec<Icon<Arc<Picture>>>,
    pub trouble: Option<Trouble>,
}

const PAUSE: u32 = 100;
/// Programs wait 7 seconds for an answer.
const PATIENCE: u32 = 5000;
/// How long after a click a program that asks where its icon is means ours.
const RECENT: Duration = Duration::from_secs(5);

const TASK_BAND: PCWSTR = w!("TaskbandHWND");
const COMMAND: u32 = WM_APP;
const GONE: u32 = WM_APP + 1;

enum Command {
    Click(Owner, Click, (i32, i32), RECT),
    Look,
    End,
}

/// Where it stands in, which only tests have another one of.
struct Scene {
    class: HSTRING,
    /// Finds the real one.
    find: Box<dyn Fn() -> std::result::Result<HWND, Trouble>>,
    /// Whether a window of the same class is somebody else's, who stands in too.
    is_other: Box<dyn Fn(HWND) -> bool>,
    /// The message that says there's a new taskbar.
    created: u32,
    /// Asks programs to say what icons they have.
    nudge: Box<dyn Fn(u32)>,
}

/// Stands in as long as it's there.
pub struct Stand {
    helper: isize,
    commands: Sender<Command>,
}

impl Stand {
    pub fn start(_: Yes, send: impl Fn(Told) + Send + 'static) -> Self {
        let scene = || Scene {
            class: HSTRING::from("Shell_TrayWnd"),
            find: Box::new(real),
            is_other: Box::new(is_other),
            created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
            nudge: Box::new(ask_everyone),
        };
        Self::with(scene, send)
    }

    fn with(
        scene: impl FnOnce() -> Scene + Send + 'static,
        send: impl Fn(Told) + Send + 'static,
    ) -> Self {
        let (commands, received) = mpsc::channel();
        let (ready, helper) = mpsc::channel();
        thread::Builder::new()
            .name("tray".into())
            .spawn(move || run(scene(), Box::new(send), received, ready))
            .expect("a thread can be started");
        Self {
            helper: helper.recv().unwrap_or_default(),
            commands,
        }
    }

    fn tell(&self, command: Command) {
        _ = self.commands.send(command);
        let helper = handle(self.helper);
        unsafe { _ = PostMessageW(Some(helper), COMMAND, WPARAM(0), LPARAM(0)) };
    }

    /// Does to an icon what the real tray does when it's clicked there. `at` is where, and `place` where the icon is, both on the
    /// screen.
    pub fn click(&self, of: Owner, click: Click, at: (i32, i32), place: RECT) {
        self.tell(Command::Click(of, click, at, place));
    }

    /// Looks for icons whose programs are gone, and tries again if something was in the way.
    pub fn look(&self) {
        self.tell(Command::Look);
    }
}

impl Drop for Stand {
    fn drop(&mut self) {
        self.tell(Command::End);
    }
}

fn handle(value: isize) -> HWND {
    HWND(value as *mut c_void)
}

/// The window of an icon. Only 32 bits of it are sent, and count.
fn window_of(value: u32) -> HWND {
    handle(value as i32 as isize)
}

fn thread_of(window: HWND) -> (u32, u32) {
    let mut pid = 0;
    let thread = unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    (thread, pid)
}

/// Why it wouldn't work now, which changes nothing.
pub fn trouble(_: Yes) -> Option<Trouble> {
    real().err()
}

/// The one of Explorer, if nobody else stands in and we have no more rights than others.
fn real() -> std::result::Result<HWND, Trouble> {
    if is_elevated() {
        return Err(Trouble::Elevated);
    }
    let explorer = thread_of(unsafe { GetShellWindow() }).1;
    let mut found = Err(Trouble::NoTaskbar);
    let mut last = None;
    while let Ok(window) = unsafe { FindWindowExW(None, last, w!("Shell_TrayWnd"), PCWSTR::null()) }
    {
        if is_other(window) {
            return Err(Trouble::Taken);
        }
        if thread_of(window).1 == explorer && explorer != 0 && found.is_err() {
            found = Ok(window);
        }
        last = Some(window);
    }
    found
}

fn is_other(window: HWND) -> bool {
    let explorer = thread_of(unsafe { GetShellWindow() }).1;
    let pid = thread_of(window).1;
    pid != 0 && pid != explorer && pid != unsafe { GetCurrentProcessId() }
}

fn is_elevated() -> bool {
    let read = || -> Result<bool> {
        unsafe {
            let mut token = HANDLE::default();
            OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
            let mut elevation = TOKEN_ELEVATION::default();
            let size = size_of::<TOKEN_ELEVATION>() as u32;
            let into = Some((&raw mut elevation).cast());
            let asked = GetTokenInformation(token, TokenElevation, into, size, &mut 0);
            _ = CloseHandle(token);
            asked.map(|()| elevation.TokenIsElevated != 0)
        }
    };
    read().unwrap_or(true)
}

/// As Explorer does when it starts, but not to itself. Programs answer by adding their icons again.
fn ask_everyone(created: u32) {
    unsafe extern "system" fn ask(window: HWND, created: LPARAM) -> BOOL {
        if is_other(window) {
            // One that has more rights and doesn't want to hear it stays as it is.
            _ = unsafe { PostMessageW(Some(window), created.0 as u32, WPARAM(0), LPARAM(0)) };
        }
        true.into()
    }
    _ = unsafe { EnumWindows(Some(ask), LPARAM(created as isize)) };
}

/// Tells the helper when a process has ended.
struct Wait {
    process: HANDLE,
    wait: HANDLE,
    to: *mut (isize, u32),
}

impl Wait {
    fn new(helper: HWND, pid: u32) -> Option<Self> {
        unsafe extern "system" fn ended(to: *mut c_void, _: bool) {
            let (helper, pid) = unsafe { *to.cast::<(isize, u32)>() };
            _ = unsafe {
                PostMessageW(Some(handle(helper)), GONE, WPARAM(pid as usize), LPARAM(0))
            };
        }
        unsafe {
            let process = OpenProcess(PROCESS_SYNCHRONIZE, false, pid).ok()?;
            let to = Box::into_raw(Box::new((helper.0 as isize, pid)));
            let mut wait = HANDLE::default();
            let context = Some(to.cast_const().cast());
            let flags = WT_EXECUTEONLYONCE;
            let started = RegisterWaitForSingleObject(
                &mut wait,
                process,
                Some(ended),
                context,
                INFINITE,
                flags,
            );
            let this = Self { process, wait, to };
            started.is_ok().then_some(this)
        }
    }
}

impl Drop for Wait {
    fn drop(&mut self) {
        unsafe {
            // Waits until it's certain that it isn't called any more.
            if !self.wait.is_invalid() {
                _ = UnregisterWaitEx(self.wait, Some(INVALID_HANDLE_VALUE));
            }
            _ = CloseHandle(self.process);
            drop(Box::from_raw(self.to));
        }
    }
}

struct Here {
    scene: Scene,
    send: Box<dyn Fn(Told)>,
    commands: Receiver<Command>,
    helper: HWND,
    /// Ours and the real one, while it stands in.
    windows: Option<(HWND, HWND)>,
    trouble: Option<Trouble>,
    icons: Icons<Arc<Picture>>,
    programs: HashMap<u32, Wait>,
    clicked: Option<(Owner, RECT, Instant)>,
    is_waiting: bool,
}

thread_local! {
    /// Never held while something is sent, as others can come in meanwhile.
    static HERE: RefCell<Option<Here>> = const { RefCell::new(None) };
}

fn with<T>(act: impl FnOnce(&mut Here) -> T) -> Option<T> {
    HERE.with_borrow_mut(|here| here.as_mut().map(act))
}

fn run(scene: Scene, send: Box<dyn Fn(Told)>, commands: Receiver<Command>, ready: Sender<isize>) {
    let result = || -> Result<()> {
        unsafe {
            _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let module = GetModuleHandleW(None)?.into();
            // Not only for messages, as it hears of a new taskbar like everyone.
            let name = HSTRING::from(format!("QuartzTrayHelper{}", GetCurrentThreadId()));
            let class = |name: &HSTRING, procedure| WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: module,
                lpszClassName: PCWSTR(name.as_ptr()),
                ..Default::default()
            };
            RegisterClassW(&class(&name, helper_procedure));
            RegisterClassW(&class(&scene.class, procedure));
            let style = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let none = PCWSTR::null();
            let helper = CreateWindowExW(
                style,
                &name,
                none,
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(module),
                None,
            )?;
            let class = scene.class.clone();
            HERE.set(Some(Here {
                scene,
                send,
                commands,
                helper,
                windows: None,
                trouble: None,
                icons: Icons::default(),
                programs: HashMap::new(),
                clicked: None,
                is_waiting: false,
            }));
            _ = ready.send(helper.0 as isize);
            let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
            let front = EVENT_SYSTEM_FOREGROUND;
            let hook = SetWinEventHook(front, front, None, Some(another_is_in_front), 0, 0, flags);
            stand_in();
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                DispatchMessageW(&message);
            }
            _ = UnhookWinEvent(hook);
            leave();
            _ = DestroyWindow(helper);
            HERE.set(None);
            _ = UnregisterClassW(&class, Some(module));
            _ = UnregisterClassW(&name, Some(module));
            Ok(())
        }
    };
    _ = result();
}

/// Puts our window over the real one and has programs say what they have.
fn stand_in() {
    leave();
    let Some(found) = with(|here| (here.scene.find)()) else {
        return;
    };
    let made = found.and_then(|real| make(real).map_err(|_| Trouble::Failed));
    let trouble = made.err();
    with(|here| {
        here.trouble = trouble;
        here.icons = Icons::default();
        here.programs.clear();
        if let Some((_, real)) = here.windows {
            let pid = thread_of(real).1;
            watch(here, pid);
        }
    });
    if trouble.is_none() {
        refresh();
        let ask = with(|here| {
            if here.windows.is_some() {
                (here.scene.nudge)(here.scene.created);
            }
        });
        debug_assert!(ask.is_some());
    }
    changed();
}

fn make(real: HWND) -> Result<()> {
    unsafe {
        let class = with(|here| here.scene.class.clone()).unwrap_or_default();
        let style = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        let module = Some(GetModuleHandleW(None)?.into());
        let none = PCWSTR::null();
        let ours = CreateWindowExW(
            style, &class, none, WS_POPUP, 0, 0, 0, 0, None, None, module, None,
        )?;
        // From programs with fewer rights, which the real one hears too.
        _ = ChangeWindowMessageFilterEx(ours, WM_COPYDATA, MSGFLT_ALLOW, None);
        with(|here| here.windows = Some((ours, real)));
        Ok(())
    }
}

/// Takes our window away.
fn leave() {
    if let Some((ours, _)) = with(|here| here.windows.take()).flatten() {
        unsafe {
            _ = RemovePropW(ours, TASK_BAND);
            _ = DestroyWindow(ours);
        }
    }
}

fn give_way(trouble: Trouble) {
    leave();
    with(|here| {
        here.trouble = Some(trouble);
        here.icons = Icons::default();
        here.programs.clear();
    });
    changed();
}

/// Keeps ours first, at the place of the real one, and with what programs look for on it.
fn refresh() {
    let Some((ours, real, class)) = with(|here| {
        let (ours, real) = here.windows?;
        Some((ours, real, here.scene.class.clone()))
    })
    .flatten() else {
        return;
    };
    unsafe {
        let first = FindWindowW(&class, PCWSTR::null()).unwrap_or_default();
        if with(|here| (here.scene.is_other)(first)) == Some(true) {
            return give_way(Trouble::Taken);
        }
        let (mut there, mut here) = (RECT::default(), RECT::default());
        _ = GetWindowRect(real, &mut there);
        _ = GetWindowRect(ours, &mut here);
        if first != ours || there != here {
            let (width, height) = (there.right - there.left, there.bottom - there.top);
            let flags = SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOSENDCHANGING;
            let (x, y) = (there.left, there.top);
            _ = SetWindowPos(ours, Some(HWND_TOPMOST), x, y, width, height, flags);
        }
        let band = GetPropW(real, TASK_BAND);
        if !band.is_invalid() && band != GetPropW(ours, TASK_BAND) {
            _ = SetPropW(ours, TASK_BAND, Some(band));
        }
    }
}

unsafe extern "system" fn another_is_in_front(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    refresh();
}

/// Has it told soon.
fn changed() {
    with(|here| {
        if !here.is_waiting {
            here.is_waiting = true;
            unsafe { SetTimer(Some(here.helper), 1, PAUSE, None) };
        }
    });
}

fn watch(here: &mut Here, pid: u32) {
    let own = unsafe { GetCurrentProcessId() };
    if pid != 0
        && pid != own
        && !here.programs.contains_key(&pid)
        && let Some(wait) = Wait::new(here.helper, pid)
    {
        here.programs.insert(pid, wait);
    }
}

fn sweep(here: &mut Here) -> bool {
    let there = |window: u32| unsafe { IsWindow(Some(window_of(window))) }.as_bool();
    here.icons.sweep(there)
}

/// What programs call themselves, for an icon that says nothing.
fn program(window: u32) -> String {
    let path = processes::path(thread_of(window_of(window)).1).unwrap_or_default();
    let file = path.rsplit('\\').next().unwrap_or_default();
    file.strip_suffix(".exe").unwrap_or(file).to_owned()
}

unsafe extern "system" fn helper_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        COMMAND => {
            while let Some(Ok(command)) = with(|here| here.commands.try_recv()) {
                match command {
                    Command::End => unsafe { PostQuitMessage(0) },
                    Command::Click(of, click, at, place) => press(of, click, at, place),
                    Command::Look => {
                        if with(|here| here.trouble.is_some()) == Some(true) {
                            stand_in();
                        } else if with(sweep) == Some(true) {
                            changed();
                        }
                    }
                }
            }
        }
        GONE => {
            let pid = wparam.0 as u32;
            let taskbar = with(|here| here.windows.map(|(_, real)| thread_of(real).1)).flatten();
            let wait = with(|here| here.programs.remove(&pid)).flatten();
            drop(wait);
            // The window of a process that's gone has none.
            if taskbar.is_some_and(|its| its == pid || its == 0) {
                give_way(Trouble::NoTaskbar);
            } else if with(sweep) == Some(true) {
                changed();
            }
        }
        WM_TIMER => {
            unsafe { _ = KillTimer(Some(window), wparam.0) };
            with(|here| {
                here.is_waiting = false;
                sweep(here);
                let told = Told {
                    icons: here.icons.seen(),
                    trouble: here.trouble,
                };
                (here.send)(told);
            });
        }
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE => refresh(),
        _ if Some(message) == with(|here| here.scene.created) => stand_in(),
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

fn press(of: Owner, click: Click, at: (i32, i32), place: RECT) {
    let icon = with(|here| {
        if click != Click::Hover {
            here.clicked = Some((of, place, Instant::now()));
        }
        here.icons.0.iter().find(|icon| icon.of == of).cloned()
    });
    let Some(icon) = icon.flatten() else { return };
    let window = window_of(icon.window);
    let Some(callback) = icon.callback else {
        return;
    };
    unsafe {
        if click != Click::Hover {
            // So that its menu can come to the front, and closes when something else is clicked.
            _ = AllowSetForegroundWindow(thread_of(window).1);
        }
        for (wparam, lparam) in click.posts(icon.version, icon.id, at) {
            _ = PostMessageW(Some(window), callback, WPARAM(wparam), LPARAM(lparam));
        }
    }
}

/// Has the real one do it, and gives its answer. 0 if it has none.
fn pass_on(real: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let mut answer = 0;
    let flags = SMTO_ABORTIFHUNG;
    let into = Some(&raw mut answer);
    unsafe { SendMessageTimeoutW(real, message, wparam, lparam, flags, PATIENCE, into) };
    LRESULT(answer as isize)
}

fn pass_on_bytes(real: HWND, wparam: WPARAM, what: usize, bytes: &[u8]) -> LRESULT {
    let copy = COPYDATASTRUCT {
        dwData: what,
        cbData: bytes.len() as u32,
        lpData: bytes.as_ptr() as *mut c_void,
    };
    pass_on(real, WM_COPYDATA, wparam, LPARAM(&raw const copy as isize))
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let real = with(|here| here.windows.map(|(_, real)| real)).flatten();
    let created = with(|here| here.scene.created);
    if let Some(real) = real {
        match message {
            WM_COPYDATA if lparam.0 != 0 => return heard(real, wparam, lparam),
            // Everyone gets this one.
            _ if Some(message) == created => return LRESULT(0),
            WM_COMMAND | WM_SYSCOMMAND | WM_HOTKEY | WM_CLOSE | WM_USER.. => {
                if unsafe { InSendMessageEx(None) } == ISMEX_NOSEND {
                    _ = unsafe { PostMessageW(Some(real), message, wparam, lparam) };
                    return LRESULT(0);
                }
                return pass_on(real, message, wparam, lparam);
            }
            _ => {}
        }
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// What the shell functions of a program send.
fn heard(real: HWND, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let copy = unsafe { *(lparam.0 as *const COPYDATASTRUCT) };
    if copy.lpData.is_null() || copy.cbData == 0 {
        return pass_on(real, WM_COPYDATA, wparam, lparam);
    }
    let bytes =
        unsafe { std::slice::from_raw_parts(copy.lpData.cast::<u8>(), copy.cbData as usize) };
    let what = copy.dwData;
    match what {
        wire::PLACE => {
            if let Some(answer) = wire::asked_place(bytes).and_then(|ask| ours_is_at(&ask)) {
                return answer;
            }
        }
        wire::APP_BAR => {
            if let Some(answer) = app_bar(real, wparam, bytes) {
                return answer;
            }
        }
        _ => {}
    }
    let said = (what == wire::ICON).then(|| Said::read(bytes)).flatten();
    // The icons of the real one's own thread. It waits for this answer and could give none meanwhile.
    let sender = handle(wparam.0 as isize);
    if thread_of(sender).0 == thread_of(real).0 && !sender.is_invalid() {
        let bytes = bytes.to_vec();
        let picture = said.as_ref().and_then(picture_of);
        unsafe { _ = ReplyMessage(LRESULT(1)) };
        let answer = pass_on_bytes(real, wparam, what, &bytes);
        if let Some(said) = said.filter(|_| answer.0 != 0) {
            take(&said, picture);
        }
        return LRESULT(1);
    }
    let mut answer = pass_on(real, WM_COPYDATA, wparam, lparam);
    let Some(said) = said else { return answer };
    let is_new = with(|here| here.icons.0.iter().all(|icon| icon.of != said.owner())) == Some(true);
    if answer.0 == 0 && said.does == Does::Add && is_new {
        // It had it before we came, and the program was only asked to say it again.
        let mut again = bytes.to_vec();
        again[4..8].copy_from_slice(&(Does::Change as u32).to_le_bytes());
        answer = pass_on_bytes(real, wparam, what, &again);
    }
    if answer.0 != 0 || said.does == Does::Remove {
        let picture = picture_of(&said);
        take(&said, picture);
    }
    answer
}

/// A copy, as the program may destroy its own as soon as it has its answer.
fn picture_of(said: &Said) -> Option<Arc<Picture>> {
    let icon = said.picture.filter(|icon| *icon != 0)?;
    let icon = HICON(window_of(icon).0);
    image::whole_icon(icon).ok().map(Arc::new)
}

fn take(said: &Said, picture: Option<Arc<Picture>>) {
    let is_new = with(|here| {
        watch(here, thread_of(window_of(said.window)).1);
        here.icons.take(said, |_| picture, program)
    });
    if is_new == Some(true) {
        changed();
    }
}

/// Where the icon is that someone just clicked here, for a window that opens next to it. The real tray knows about the others.
fn ours_is_at((of, size): &(Owner, bool)) -> Option<LRESULT> {
    let (clicked, place, when) = with(|here| here.clicked).flatten()?;
    if clicked != *of || when.elapsed() > RECENT {
        return None;
    }
    let (x, y) = if *size {
        (place.right - place.left, place.bottom - place.top)
    } else {
        (place.left, place.top)
    };
    Some(LRESULT(
        (x as u16 as u32 | (y as u16 as u32) << 16) as i32 as isize,
    ))
}

/// Where in what `SHAppBarMessage` sends the memory is that has the answer, and the process that memory was made for.
const SHARED: usize = 0x30;
const SHARED_FOR: usize = 0x38;
const APP_BAR_SIZE: usize = 0x40;
/// Of the part that's in that memory.
const APP_BAR_DATA: usize = 0x28;

/// The memory is made for the process of the window that was found, which is ours. The real one needs its own.
fn app_bar(real: HWND, wparam: WPARAM, bytes: &[u8]) -> Option<LRESULT> {
    if bytes.len() < APP_BAR_SIZE {
        return None;
    }
    let shared = usize::from_le_bytes(bytes[SHARED..SHARED + 8].try_into().ok()?);
    let pid = u32::from_le_bytes(bytes[SHARED_FOR..SHARED_FOR + 4].try_into().ok()?);
    if shared == 0 || pid != unsafe { GetCurrentProcessId() } {
        return None;
    }
    unsafe {
        let shared = HANDLE(shared as *mut c_void);
        let ours = SHLockShared(shared, pid);
        if ours.is_null() {
            return None;
        }
        let its_pid = thread_of(real).1;
        let theirs = SHAllocShared(Some(ours), APP_BAR_DATA as u32, its_pid);
        let answer = (!theirs.is_invalid()).then(|| {
            let mut bytes = bytes.to_vec();
            bytes[SHARED..SHARED + 8].copy_from_slice(&(theirs.0 as usize).to_le_bytes());
            bytes[SHARED_FOR..SHARED_FOR + 4].copy_from_slice(&its_pid.to_le_bytes());
            let answer = pass_on_bytes(real, wparam, wire::APP_BAR, &bytes);
            let filled = SHLockShared(theirs, its_pid);
            if !filled.is_null() {
                std::ptr::copy_nonoverlapping(filled.cast::<u8>(), ours.cast(), APP_BAR_DATA);
                _ = SHUnlockShared(filled);
            }
            _ = SHFreeShared(theirs, its_pid);
            answer
        });
        _ = SHUnlockShared(ours);
        answer
    }
}

#[cfg(test)]
mod tests;
