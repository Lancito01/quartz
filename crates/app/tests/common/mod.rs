//! What the tests of the real program share: a running one, and ways to ask it and to point at it.
#![allow(dead_code)]

pub mod pointer;

use quartz_core::settings::Settings;
use serde_json::{Value, json};
use std::{
    fs,
    os::windows::io::AsRawHandle,
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::*,
    Graphics::{Dwm::DwmFlush, Gdi::*},
    System::{DataExchange::COPYDATASTRUCT, Threading::*},
    UI::{HiDpi::*, WindowsAndMessaging::*},
};
use windows_core::{BOOL, HSTRING, w};

/// One bar and one settings window at a time.
static ALONE: Mutex<()> = Mutex::new(());

/// The turn on the screen, until it's dropped.
pub struct Alone {
    turn: HANDLE,
    _here: MutexGuard<'static, ()>,
}

/// Waits for the other tests here, and for those of another copy of the project. `tools/alone.ps1` waits for the same.
pub fn alone() -> Alone {
    unsafe { _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let here = ALONE.lock().unwrap_or_else(|failed| failed.into_inner());
    let turn = unsafe { CreateMutexW(None, false, w!("Local\\Quartz.Tests.Screen")) }.unwrap();
    let got = unsafe { WaitForSingleObject(turn, 10 * 60 * 1000) };
    assert!(
        got == WAIT_OBJECT_0 || got == WAIT_ABANDONED,
        "other tests kept the screen for ten minutes"
    );
    Alone { turn, _here: here }
}

impl Drop for Alone {
    fn drop(&mut self) {
        unsafe {
            _ = ReleaseMutex(self.turn);
            _ = CloseHandle(self.turn);
        }
    }
}

/// Whether a part of a long test is to run. All of them do, unless `TEST_PART` names the ones to, like `weather,keys`.
pub fn run_part(name: &str) -> bool {
    let asked = std::env::var("TEST_PART").unwrap_or_default();
    let run = asked.is_empty() || asked.split(',').any(|one| one == name);
    if !run {
        println!("left out: {name}");
    }
    run
}

/// The DLL of a widget in this workspace, built anew if its source changed. In a folder of its own: built with less
/// turned on than the whole run is, it would replace libraries the run still needs.
pub fn dll(name: &str) -> PathBuf {
    let target = Path::new(env!("CARGO_BIN_EXE_quartz")).parent().unwrap();
    let apart = target.parent().unwrap().join("dropped");
    let built = Command::new(env!("CARGO"))
        .args(["build", "-j", "4", "-p", name, "--target-dir"])
        .arg(&apart)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .status();
    assert!(built.unwrap().success());
    apart.join("debug").join(name.replace('-', "_") + ".dll")
}

/// As someone would, but in one step, so that it's never read half written.
pub fn drop_in(bar: &Running, name: &str, bytes: &[u8]) {
    let folder = bar.home.join("widgets");
    fs::create_dir_all(&folder).unwrap();
    let new = folder.join("new");
    fs::write(&new, bytes).unwrap();
    fs::rename(new, folder.join(name)).unwrap();
}

/// Says yes on the flyout that asks about widgets, which opens by itself.
pub fn allow(bar: &Running, name: &str) {
    let id = format!("{name} Allow");
    let found = |s: &Value| {
        s["flyout"]["parts"]
            .as_array()?
            .iter()
            .find(|part| part["id"] == id.as_str())
            .cloned()
    };
    let status = bar.until("the question", |s| found(s).is_some());
    bar.picture("asked");
    let [x, y, width, height] = numbers(&found(&status).unwrap()["place"]);
    let [left, top, ..] = numbers(&status["flyout"]["window"]);
    let window = handle(&status["flyout"]["handle"]);
    click_at(window, x + width / 2 - left, y + height / 2 - top);
}

pub struct Running {
    pub home: PathBuf,
    pub process: Child,
}

impl Running {
    /// With `more` in its environment.
    pub fn start(port: u16, more: &[(&str, &str)]) -> Self {
        let home = std::env::temp_dir().join(format!("quartz-test-{port}-{}", std::process::id()));
        fs::create_dir_all(&home).unwrap();
        // Or the settings window would start by explaining pinning, over everything.
        fs::write(home.join("pins-explained"), "").unwrap();
        no_game();
        let process = Command::new(env!("CARGO_BIN_EXE_quartz"))
            .env("QUARTZ_HOME", &home)
            .env("QUARTZ_MONITOR", monitor().0)
            // As in the program that's used: the settings open where the pointer is, unless a test says where.
            .env(
                "QUARTZ_SETTINGS_MONITOR",
                std::env::var("TEST_SETTINGS_MONITOR").unwrap_or_else(|_| "pointer".into()),
            )
            .env("QUARTZ_GLAZEWM_PORT", port.to_string())
            .envs(more.iter().copied())
            .spawn()
            .unwrap();
        Self { home, process }
    }

    pub fn ask(&self, args: &[&str]) -> (bool, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_quartz"))
            .env("QUARTZ_HOME", &self.home)
            .args(args)
            .output()
            .unwrap();
        (
            output.status.success(),
            String::from_utf8_lossy(&output.stdout).into_owned()
                + &String::from_utf8_lossy(&output.stderr),
        )
    }

    /// With `TEST_PICTURES=folder`, saves the bar as `<test>--<case>.png`, so that whoever sees the picture knows what
    /// makes it again.
    pub fn picture(&self, case: &str) {
        let Some(folder) = std::env::var_os("TEST_PICTURES") else {
            return;
        };
        std::thread::sleep(Duration::from_millis(700));
        let test = std::thread::current().name().unwrap().replace("::", "-");
        let saved = Command::new("pwsh")
            .args(["-NoProfile", "-File"])
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/look.ps1"))
            .arg(PathBuf::from(folder).join(format!("{test}--{case}.png")))
            .args(["-Exe", env!("CARGO_BIN_EXE_quartz")])
            .env("QUARTZ_HOME", &self.home)
            .status();
        assert!(saved.unwrap().success());
    }

    /// With `TEST_PICTURES`, the settings window, if nothing of anyone else's lies over it.
    pub fn settings_picture(&self, case: &str) {
        let Some(folder) = std::env::var_os("TEST_PICTURES") else {
            return;
        };
        std::thread::sleep(Duration::from_millis(500));
        let (window, mut at) = (self.settings(), RECT::default());
        // Over the others for the picture, without the focus.
        let put = |after| unsafe {
            let how = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            SetWindowPos(window, Some(after), 0, 0, 0, 0, how).unwrap();
        };
        put(HWND_TOPMOST);
        // What it says about something stays over it.
        let tips = self.tips();
        for tip in &tips {
            let how = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            unsafe { SetWindowPos(*tip, Some(HWND_TOPMOST), 0, 0, 0, 0, how) }.unwrap();
        }
        std::thread::sleep(Duration::from_millis(100));
        unsafe { GetWindowRect(window, &mut at) }.unwrap();
        let (wide, tall) = (at.right - at.left, at.bottom - at.top);
        for step in 0..400 {
            let x = at.left + 12 + (wide - 24) * (step % 20) / 19;
            let y = at.top + 12 + (tall - 24) * (step / 20) / 19;
            let there = unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) };
            if there != window && !tips.contains(&there) {
                put(HWND_NOTOPMOST);
                println!("no picture of {case}: something lies over it");
                return;
            }
        }
        let test = std::thread::current().name().unwrap().to_owned();
        let saved = Command::new("pwsh")
            .args(["-NoProfile", "-File"])
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/shot.ps1"))
            .arg(PathBuf::from(folder).join(format!("{test}--{case}.png")))
            .args(["-X", &at.left.to_string(), "-Y", &at.top.to_string()])
            .args(["-Width", &wide.to_string(), "-Height", &tall.to_string()])
            .status();
        put(HWND_NOTOPMOST);
        assert!(saved.unwrap().success());
    }

    /// The tips of this program that show now.
    fn tips(&self) -> Vec<HWND> {
        let (mut all, mut last) = (Vec::new(), None);
        while let Ok(tip) = unsafe { FindWindowExW(None, last, w!("Quartz.Tip"), None) } {
            let mut process = 0;
            unsafe { GetWindowThreadProcessId(tip, Some(&mut process)) };
            if process == self.process.id() && unsafe { IsWindowVisible(tip) }.as_bool() {
                all.push(tip);
            }
            last = Some(tip);
        }
        all
    }

    /// Changes a setting in the file as `quartz set` does, without starting a program for it.
    pub fn set(&self, path: &str, value: &str) {
        let value = serde_json::from_str::<Value>(value).unwrap_or_else(|_| json!(value));
        let file = self.home.join("config.json");
        let text = fs::read_to_string(&file).unwrap_or_default();
        let new = self.home.join("config.json.test");
        fs::write(&new, Settings::edit(&text, path, value).unwrap()).unwrap();
        fs::rename(new, file).unwrap();
    }

    /// Asks the bar itself, as `quartz status` does, which a process for each time would make slow.
    fn try_status(&self) -> Option<Value> {
        let path = self.home.join("status.json");
        _ = fs::remove_file(&path);
        let window =
            unsafe { FindWindowW(w!("Quartz.Main"), &HSTRING::from(self.home.as_path())).ok()? };
        let nothing = COPYDATASTRUCT::default();
        let start = Instant::now();
        unsafe {
            let what = LPARAM(&raw const nothing as isize);
            SendMessageW(window, WM_COPYDATA, Some(WPARAM(0)), Some(what));
        }
        while start.elapsed() < Duration::from_secs(3) {
            if let Some(text) = fs::read_to_string(&path).ok().filter(|t| t.ends_with('\n')) {
                return serde_json::from_str(&text).ok();
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        None
    }

    pub fn status(&self) -> Value {
        let status = self.try_status();
        status.unwrap_or_else(|| panic!("it doesn't answer\n{}", self.log()))
    }

    /// The status once it's as wanted.
    pub fn until(&self, what: &str, wanted: impl Fn(&Value) -> bool) -> Value {
        let start = Instant::now();
        loop {
            // It may only just have been started.
            let status = self.try_status().unwrap_or_default();
            if !status.is_null() && wanted(&status) {
                return status;
            }
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "never saw {what}: {status:#}\n{}",
                self.log()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// The status once everything has its place. What plays and how loud it is come in one by one at the start.
    pub fn settled(&self) -> Value {
        let mut last = (self.status(), Instant::now());
        loop {
            std::thread::sleep(Duration::from_millis(20));
            let status = self.status();
            if status["items"] != last.0["items"] || status["islands"] != last.0["islands"] {
                last = (status, Instant::now());
            } else if last.1.elapsed() > Duration::from_millis(250) {
                return status;
            }
        }
    }

    /// Waits for something that isn't in the status.
    pub fn soon(&self, what: &str, there: impl Fn() -> bool) {
        let start = Instant::now();
        while !there() {
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "never saw {what}\n{}",
                self.log()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// The window that takes the pointer on the main bar.
    pub fn input(&self) -> HWND {
        handle(&self.status()["input"])
    }

    pub fn settings(&self) -> HWND {
        handle(&self.status()["settings"]["window"])
    }

    /// The one that hears about monitors, keys and the wallpaper.
    pub fn main(&self) -> HWND {
        unsafe { FindWindowW(w!("Quartz.Main"), &HSTRING::from(self.home.as_path())) }.unwrap()
    }

    pub fn log(&self) -> String {
        fs::read_to_string(self.home.join("quartz.log")).unwrap_or_default()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        _ = self.process.kill();
        // Or its windows could still be there when the next test has the screen.
        _ = self.process.wait();
        _ = fs::remove_dir_all(&self.home);
    }
}

pub fn numbers(rect: &Value) -> [i32; 4] {
    std::array::from_fn(|i| rect[i].as_i64().unwrap() as i32)
}

pub fn handle(number: &Value) -> HWND {
    HWND(number.as_i64().unwrap() as *mut _)
}

pub struct Screen {
    pub name: String,
    pub rect: RECT,
    pub primary: bool,
}

pub fn screens() -> Vec<Screen> {
    unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        unsafe {
            _ = GetMonitorInfoW(monitor, (&raw mut info).cast());
            let name = String::from_utf16_lossy(&info.szDevice);
            (*(list.0 as *mut Vec<Screen>)).push(Screen {
                name: name.trim_end_matches('\0').to_owned(),
                rect: info.monitorInfo.rcMonitor,
                primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
            });
        }
        TRUE
    }
    let mut all: Vec<Screen> = Vec::new();
    unsafe { _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&raw mut all as isize)) };
    all.sort_by_key(|screen| (!screen.primary, screen.name.clone()));
    all
}

fn pick(asked: &str, usual: impl Fn(&Screen) -> bool) -> (String, RECT) {
    let asked = std::env::var(asked).ok();
    let mut all = screens();
    let at = all
        .iter()
        .position(|screen| Some(&screen.name) == asked.as_ref())
        .or_else(|| all.iter().position(usual))
        .unwrap_or(0);
    let Screen { name, rect, .. } = all.swap_remove(at);
    (name, rect)
}

/// Where bars are tested: on the main monitor, as whoever uses this PC wants to follow it.
pub fn monitor() -> (String, RECT) {
    pick("TEST_MONITOR", |screen| screen.primary)
}

/// Where the settings window would open now, without the focus: on the monitor the pointer is on.
pub fn settings_monitor() -> (String, RECT) {
    let mut at = POINT::default();
    unsafe { _ = GetCursorPos(&mut at) };
    pick("TEST_SETTINGS_MONITOR", |screen| {
        unsafe { PtInRect(&screen.rect, at) }.as_bool()
    })
}

/// Waits while a game is in front, or what looks like one: a window without a title that covers its monitor. Nothing of a
/// test should show over it, or make it lose the focus.
pub fn no_game() {
    if std::env::var_os("TEST_OVER_FULLSCREEN").is_some() {
        return;
    }
    let start = Instant::now();
    loop {
        let (window, mut rect, mut class) =
            (unsafe { GetForegroundWindow() }, RECT::default(), [0; 64]);
        let length = unsafe {
            _ = GetWindowRect(window, &mut rect);
            GetClassNameW(window, &mut class).max(0) as usize
        };
        let class = String::from_utf16_lossy(&class[..length]);
        let titled =
            unsafe { GetWindowLongW(window, GWL_STYLE) } as u32 & WS_CAPTION.0 == WS_CAPTION.0;
        let shell =
            ["Progman", "WorkerW"].contains(&class.as_str()) || class.starts_with("Quartz.");
        let covers = screens().iter().any(|screen| {
            rect.left <= screen.rect.left
                && rect.top <= screen.rect.top
                && rect.right >= screen.rect.right
                && rect.bottom >= screen.rect.bottom
        });
        if window.is_invalid() || titled || shell || !covers {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(300),
            "a game is in front: test later, or set TEST_OVER_FULLSCREEN if it isn't one"
        );
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// A click of someone on what's there, as messages.
pub fn click_at(window: HWND, x: i32, y: i32) {
    let at = LPARAM(((y as u32 as isize & 0xffff) << 16) | (x as u32 as isize & 0xffff));
    for (message, held) in [(WM_LBUTTONDOWN, 1), (WM_LBUTTONUP, 0)] {
        unsafe { PostMessageW(Some(window), message, WPARAM(held), at).unwrap() };
    }
}

impl Running {
    /// Where something is in the settings window, which scrolls down to it if it has to.
    pub fn place(&self, name: &str) -> [i32; 4] {
        let window = self.settings();
        let mut inside = RECT::default();
        unsafe { GetClientRect(window, &mut inside).unwrap() };
        let mut before = -1.0;
        loop {
            let status = self.status();
            let place = &status["settings"]["places"][name];
            assert!(place.is_array(), "{name} isn't on the page: {status:#}");
            let [_, y, _, height] = numbers(place);
            let scrolled = status["settings"]["scroll"].as_f64().unwrap();
            if y + height <= inside.bottom || scrolled == before {
                return numbers(place);
            }
            before = scrolled;
            let down = WPARAM((-120i32 as u16 as usize) << 16);
            unsafe { SendMessageW(window, WM_MOUSEWHEEL, Some(down), Some(LPARAM(0))) };
        }
    }

    pub fn click(&self, name: &str) {
        let [x, y, width, height] = self.place(name);
        click_at(self.settings(), x + width / 2, y + height / 2);
    }

    /// The middle of the map of the windows, from the left of the main bar's window.
    pub fn map_middle(&self) -> i32 {
        let status = self.status();
        let place = &status["beside"]["layout"];
        let number = |index: usize| place[index].as_f64().expect("the map is there") as i32;
        number(0) + number(1) / 2 - numbers(&status["window"])[0]
    }

    /// The middle of one of the islands, or of something on them, on the screen.
    pub fn middle(&self, item: Option<&str>) -> (i32, i32) {
        let status = self.status();
        let [_, top, _, height] = numbers(&status["islands"][0]);
        let y = top + height / 2;
        let Some(item) = item else {
            let [left, _, width, _] = numbers(&status["islands"][0]);
            return (left + width / 2, y);
        };
        let items = status["items"].as_array().unwrap();
        let item = items.iter().find(|i| i["item"] == item).unwrap();
        // Those that aren't there aren't in the list.
        let groups = status["groups"].as_array().unwrap();
        let island = groups.iter().position(|group| *group == item["island"]);
        let island = numbers(&status["islands"][island.unwrap()]);
        let number = |name: &str| item[name].as_f64().unwrap() as i32;
        (island[0] + number("x") + number("width") / 2, y)
    }
}

mod pdh {
    //! Windows' performance counters, which the `windows` crate only has with a feature that nothing else needs.

    #[repr(C)]
    pub struct Item {
        pub name: *const u16,
        pub status: u32,
        pub value: f64,
    }

    #[link(name = "pdh")]
    unsafe extern "system" {
        pub fn PdhOpenQueryW(source: *const u16, user: usize, query: *mut isize) -> u32;
        pub fn PdhAddEnglishCounterW(q: isize, path: *const u16, user: usize, c: *mut isize)
        -> u32;
        pub fn PdhCollectQueryData(query: isize) -> u32;
        pub fn PdhGetFormattedCounterArrayW(
            counter: isize,
            format: u32,
            size: *mut u32,
            count: *mut u32,
            items: *mut Item,
        ) -> u32;
        pub fn PdhCloseQuery(query: isize) -> u32;
    }

    pub struct Query(isize);

    impl Query {
        pub fn new() -> Self {
            let mut query = 0;
            unsafe { PdhOpenQueryW(std::ptr::null(), 0, &mut query) };
            Self(query)
        }

        pub fn add(&self, path: &str) -> isize {
            let path: Vec<u16> = path.encode_utf16().chain([0]).collect();
            let mut counter = 0;
            unsafe { PdhAddEnglishCounterW(self.0, path.as_ptr(), 0, &mut counter) };
            counter
        }

        pub fn collect(&self) {
            unsafe { PdhCollectQueryData(self.0) };
        }

        /// The instances of a counter and their values.
        pub fn read(&self, counter: isize) -> Vec<(String, f64)> {
            // As numbers with a fraction, and more than 100% of a core if that's what it is.
            const FORMAT: u32 = 0x200 | 0x8000;
            let (mut size, mut count) = (0, 0);
            let none = std::ptr::null_mut();
            unsafe { PdhGetFormattedCounterArrayW(counter, FORMAT, &mut size, &mut count, none) };
            let mut room = vec![0u64; size as usize / 8 + 1];
            let items = room.as_mut_ptr().cast::<Item>();
            let failed = unsafe {
                PdhGetFormattedCounterArrayW(counter, FORMAT, &mut size, &mut count, items)
            };
            if failed != 0 {
                return Vec::new();
            }
            let items = unsafe { std::slice::from_raw_parts(items, count as usize) };
            let name = |mut at: *const u16| {
                let mut all = Vec::new();
                unsafe {
                    while *at != 0 {
                        all.push(*at);
                        at = at.add(1);
                    }
                }
                String::from_utf16_lossy(&all)
            };
            items
                .iter()
                // The other numbers are for one that can't be told yet or has gone.
                .filter(|item| item.status <= 1)
                .map(|item| (name(item.name), item.value))
                .collect()
        }
    }

    impl Drop for Query {
        fn drop(&mut self) {
            unsafe { PdhCloseQuery(self.0) };
        }
    }
}

/// Processor time a process or thread has had, in milliseconds.
fn had(
    of: HANDLE,
    times: unsafe fn(
        HANDLE,
        *mut FILETIME,
        *mut FILETIME,
        *mut FILETIME,
        *mut FILETIME,
    ) -> windows_core::Result<()>,
) -> f64 {
    let mut all = [FILETIME::default(); 4];
    let [a, b, c, d] = &mut all;
    unsafe { _ = times(of, a, b, c, d) };
    let ms = |t: FILETIME| {
        ((u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)) as f64 / 10_000.0
    };
    ms(all[2]) + ms(all[3])
}

/// What the PC does while something heavy goes on, from `Running::record` until it's finished.
pub struct Recording {
    what: String,
    process: isize,
    began: Instant,
    cpu: f64,
    done: Arc<AtomicBool>,
    samples: Option<JoinHandle<(Vec<[f64; 6]>, f64)>>,
    frames: Option<JoinHandle<(Vec<f64>, f64)>>,
}

impl Recording {
    /// Says in one line what it saw, and gives the processor time of the program meanwhile, in milliseconds.
    pub fn finish(mut self) -> f64 {
        let cpu = had(HANDLE(self.process as *mut _), GetProcessTimes) - self.cpu;
        let long = self.began.elapsed().as_secs_f64();
        self.done.store(true, Ordering::SeqCst);
        let (samples, own) = self.samples.take().unwrap().join().unwrap();
        let (mut frames, waiting) = self.frames.take().unwrap().join().unwrap();
        let own = own + waiting;
        let of = |index: usize| {
            let all = samples.iter().map(|sample| sample[index]);
            let count = samples.len().max(1) as f64;
            format!(
                "{:.0}/{:.0}",
                all.clone().sum::<f64>() / count,
                all.fold(0.0, f64::max)
            )
        };
        frames.sort_by(f64::total_cmp);
        let usual = frames.get(frames.len() / 2).copied().unwrap_or_default();
        let late = frames.iter().filter(|frame| **frame > usual * 1.5).count();
        println!(
            "load {}, {long:.1} s, average/peak: quartz.exe {:.0}% of a core, {} MB; dwm {}%; PC {}%; \
             GPU 3D dwm {}%, all {}%; {late} late frames of {}, worst {:.0} ms (usual {usual:.1}); \
             recording {:.1}% of a core",
            self.what,
            cpu / long / 10.0,
            of(5),
            of(0),
            of(1),
            of(2),
            of(3),
            frames.len(),
            frames.last().copied().unwrap_or_default(),
            own / long / 10.0,
        );
        cpu
    }
}

impl Running {
    pub fn record(&self, what: &str) -> Recording {
        let done = Arc::new(AtomicBool::new(false));
        let process = HANDLE(self.process.as_raw_handle());
        let (stop, pid) = (done.clone(), self.process.id());
        let samples = std::thread::spawn(move || {
            let query = pdh::Query::new();
            let dwm = query.add(r"\Process V2(dwm:*)\% Processor Time");
            let all = query.add(r"\Processor Information(_Total)\% Processor Time");
            let gpu = query.add(r"\GPU Engine(*engtype_3D)\Utilization Percentage");
            let memory = query.add(&format!(r"\Process V2(window:{pid})\Working Set - Private"));
            let ids = query.add(r"\Process V2(dwm:*)\Process ID");
            query.collect();
            // Not counting what it costs to find the counters, which is once and holds nothing up.
            let setup = had(unsafe { GetCurrentThread() }, GetThreadTimes);
            let mut samples = Vec::new();
            loop {
                let start = Instant::now();
                while start.elapsed() < Duration::from_millis(500) && !stop.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(10));
                }
                let last = stop.load(Ordering::SeqCst);
                // The rest of a stretch counts if it's long enough to say something.
                if !last || start.elapsed() > Duration::from_millis(200) || samples.is_empty() {
                    query.collect();
                    let sum = |counter| query.read(counter).iter().map(|one| one.1).sum::<f64>();
                    let ids: Vec<String> = query
                        .read(ids)
                        .iter()
                        .map(|id| format!("pid_{}_", id.1))
                        .collect();
                    let engines = query.read(gpu);
                    let of_dwm = engines
                        .iter()
                        .filter(|engine| ids.iter().any(|id| engine.0.starts_with(id)));
                    samples.push([
                        sum(dwm),
                        sum(all),
                        of_dwm.map(|engine| engine.1).sum(),
                        engines.iter().map(|engine| engine.1).sum(),
                        0.0,
                        sum(memory) / 1048576.0,
                    ]);
                }
                if last {
                    let own = had(unsafe { GetCurrentThread() }, GetThreadTimes) - setup;
                    return (samples, own);
                }
            }
        });
        // A picture of the whole screen is made at every refresh, so a long wait for one is a hitch anyone could see.
        let stop = done.clone();
        let frames = std::thread::spawn(move || {
            unsafe { _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
            let mut frames = Vec::new();
            let own = || had(unsafe { GetCurrentThread() }, GetThreadTimes);
            unsafe { _ = DwmFlush() };
            let mut last = Instant::now();
            while !stop.load(Ordering::SeqCst) {
                unsafe { _ = DwmFlush() };
                frames.push(last.elapsed().as_secs_f64() * 1000.0);
                last = Instant::now();
            }
            (frames, own())
        });
        Recording {
            what: what.into(),
            process: process.0 as isize,
            began: Instant::now(),
            cpu: had(process, GetProcessTimes),
            done,
            samples: Some(samples),
            frames: Some(frames),
        }
    }
}
