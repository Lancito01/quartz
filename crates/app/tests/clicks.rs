//! Clicks, keys and hiding, on the real bar over a stand-in for a game. Nothing is done to the real sound or player.
//! The long test runs in parts, of which `TEST_PART` can name some: tips, beside, through, hidden, keys.

mod common;

use common::{Running, alone, click_at, handle, monitor, numbers, run_part};
use serde_json::{Value, json};
use std::{
    fs,
    sync::{
        atomic::{AtomicU32, Ordering::SeqCst},
        mpsc,
    },
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{
        LibraryLoader::GetModuleHandleW, SystemInformation::GetTickCount,
        Threading::GetCurrentThreadId,
    },
    UI::{
        Controls::WM_MOUSELEAVE,
        HiDpi::*,
        Input::{KeyboardAndMouse::*, *},
        WindowsAndMessaging::*,
    },
};
use windows_core::w;

fn wait(milliseconds: u64) {
    std::thread::sleep(Duration::from_millis(milliseconds));
}

/// What a stand-in game saw: buttons through raw input, as most games read them, and as messages.
static RAW: AtomicU32 = AtomicU32::new(0);
static CLICKS: AtomicU32 = AtomicU32::new(0);

struct Game {
    window: HWND,
    thread: u32,
    before: HWND,
    pointer: POINT,
}

impl Game {
    /// A borderless window over the whole monitor that has the focus.
    fn start(rect: RECT, topmost: bool) -> Self {
        quiet();
        let mut pointer = POINT::default();
        unsafe { _ = GetCursorPos(&mut pointer) };
        let before = unsafe { GetForegroundWindow() };
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || unsafe {
            _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let instance = GetModuleHandleW(None).unwrap().into();
            let class = WNDCLASSW {
                lpfnWndProc: Some(game),
                hInstance: instance,
                lpszClassName: w!("Quartz.Test.Game"),
                hbrBackground: CreateSolidBrush(COLORREF(0x402818)),
                ..Default::default()
            };
            RegisterClassW(&class);
            let window = CreateWindowExW(
                // Not one that GlazeWM would put somewhere else.
                WS_EX_TOOLWINDOW
                    | if topmost {
                        WS_EX_TOPMOST
                    } else {
                        WINDOW_EX_STYLE(0)
                    },
                class.lpszClassName,
                w!("A stand-in for a game"),
                WS_POPUP,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                None,
                None,
                Some(instance),
                None,
            )
            .unwrap();
            let mouse = RAWINPUTDEVICE {
                usUsagePage: 1,
                usUsage: 2,
                hwndTarget: window,
                ..Default::default()
            };
            RegisterRawInputDevices(&[mouse], size_of::<RAWINPUTDEVICE>() as u32).unwrap();
            _ = ShowWindow(window, SW_SHOW);
            bring(window);
            tx.send((window.0 as isize, GetCurrentThreadId())).unwrap();
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                DispatchMessageW(&message);
            }
            _ = DestroyWindow(window);
        });
        let (window, thread) = rx.recv().unwrap();
        wait(200);
        let game = Self {
            window: HWND(window as *mut _),
            thread,
            before,
            pointer,
        };
        let mut now = RECT::default();
        unsafe { _ = GetWindowRect(game.window, &mut now) };
        assert_eq!(now, rect, "the stand-in was moved");
        game
    }

    /// Raw presses and clicks since the last time.
    fn saw(&self) -> (u32, u32) {
        wait(60);
        (RAW.swap(0, SeqCst), CLICKS.swap(0, SeqCst))
    }

    fn in_front(&self) -> bool {
        unsafe { GetForegroundWindow() == self.window }
    }
}

impl Drop for Game {
    fn drop(&mut self) {
        unsafe { _ = SetCursorPos(self.pointer.x, self.pointer.y) };
        bring(self.before);
        unsafe { _ = PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
        wait(100);
    }
}

extern "system" fn game(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_INPUT => {
                let mut input = RAWINPUT::default();
                let mut size = size_of::<RAWINPUT>() as u32;
                GetRawInputData(
                    HRAWINPUT(lparam.0 as *mut _),
                    RID_INPUT,
                    Some((&raw mut input).cast()),
                    &mut size,
                    size_of::<RAWINPUTHEADER>() as u32,
                );
                let flags = input.data.mouse.Anonymous.Anonymous.usButtonFlags;
                if u32::from(flags) & RI_MOUSE_MIDDLE_BUTTON_DOWN != 0 {
                    RAW.fetch_add(1, SeqCst);
                }
            }
            WM_MBUTTONDOWN => {
                CLICKS.fetch_add(1, SeqCst);
            }
            _ => {}
        }
        DefWindowProcW(window, message, wparam, lparam)
    }
}

/// To the front, which Windows allows to whoever got input last.
fn bring(window: HWND) {
    unsafe {
        mouse(MOUSE_EVENT_FLAGS(0));
        _ = SetForegroundWindow(window);
    }
}

/// Waits until nobody has touched the mouse or the keyboard for a while, as this PC may be in use.
fn quiet() {
    let start = Instant::now();
    loop {
        let mut last = LASTINPUTINFO {
            cbSize: size_of::<LASTINPUTINFO>() as u32,
            ..Default::default()
        };
        unsafe { _ = GetLastInputInfo(&mut last) };
        if unsafe { GetTickCount() }.wrapping_sub(last.dwTime) > 4000 {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(400),
            "this PC is in use"
        );
        wait(50);
    }
}

/// Moves the real pointer the way a mouse does, which hooks see too.
fn go((x, y): (i32, i32)) {
    let [left, top, width, height] = [
        SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN,
        SM_CXVIRTUALSCREEN,
        SM_CYVIRTUALSCREEN,
    ]
    .map(|metric| i64::from(unsafe { GetSystemMetrics(metric) }));
    let part = |at: i32, start: i64, size: i64| {
        (((i64::from(at) - start) * 65536 + size / 2) / size) as i32
    };
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: part(x, left, width),
                dy: part(y, top, height),
                dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                ..Default::default()
            },
        },
    };
    unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
}

fn mouse(what: MOUSE_EVENT_FLAGS) {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: what,
                ..Default::default()
            },
        },
    };
    unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
}

/// Clicks for real, but only on something of this test. Other windows can move at any time, and a click on one of those
/// would do something to whoever uses this PC.
/// With the middle button, which does something that's quicker to see than a flyout.
fn real_click((x, y): (i32, i32), allowed: &[HWND]) {
    let ours = || allowed.contains(&at((x, y)));
    assert!(ours(), "something else is there");
    go((x, y));
    wait(40);
    assert!(ours(), "something else came there");
    mouse(MOUSEEVENTF_MIDDLEDOWN);
    wait(30);
    mouse(MOUSEEVENTF_MIDDLEUP);
}

fn real_keys(keys: &[VIRTUAL_KEY]) {
    let key = |key: &VIRTUAL_KEY, flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: *key,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let down = keys.iter().map(|k| key(k, KEYBD_EVENT_FLAGS(0)));
    let up = keys.iter().rev().map(|k| key(k, KEYEVENTF_KEYUP));
    let all: Vec<_> = down.chain(up).collect();
    unsafe { SendInput(&all, size_of::<INPUT>() as i32) };
}

fn at((x, y): (i32, i32)) -> HWND {
    unsafe { WindowFromPoint(POINT { x, y }) }
}

fn done(status: &Value) -> usize {
    status["pretended"].as_array().unwrap().len()
}

/// The numbers Windows gives the keys back by.
const CLICK_THROUGH: usize = 1;
const TOGGLE_BAR: usize = 2;
const MUTE: usize = 4;
const MOVE_BAR: usize = 25;

/// Uses the real mouse and keyboard for a few seconds, so it only runs when asked for:
/// `cargo test -p quartz --test clicks -- --ignored --nocapture`
#[test]
#[ignore = "moves the real mouse"]
fn a_game_and_real_clicks() {
    let _alone = alone();
    let (_, rect) = monitor();
    let bar = Running::start(1, &[("QUARTZ_PRETEND", "sound")]);
    bar.until("the volume", |s| !s["volume"]["percent"].is_null());
    assert!(bar.ask(&["set", "keys.mute", "Ctrl+Alt+Shift+F14"]).0);
    wait(700);
    let volume = bar.middle(Some("volume"));
    println!("volume at {volume:?} on {rect:?}");
    let away = ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);
    let mut results = Vec::new();
    for topmost in [false, true] {
        let game = Game::start(rect, topmost);
        let covered = at(volume) == game.window;
        let before = done(&bar.status());
        let front = game.in_front();
        game.saw();
        real_click(volume, &[bar.input(), game.window]);
        let (raw, clicks) = game.saw();
        go(away);
        let muted = done(&bar.until("anything", |_| true)) - before;
        results.push(json!({
            "topmost": topmost, "bar covered": covered, "game in front": front, "game still in front": game.in_front(),
            "game saw raw": raw, "game saw clicks": clicks, "bar muted": muted,
        }));
        real_keys(&[VK_CONTROL, VK_MENU, VK_SHIFT, VK_F14]);
        wait(100);
        results.push(json!({"key muted": done(&bar.status()) - before - muted}));
    }
    // The game waits while the pointer is on the bar.
    assert!(bar.ask(&["set", "bar.holdFocus", "true"]).0);
    wait(500);
    {
        let game = Game::start(rect, false);
        let before = done(&bar.status());
        go(volume);
        wait(350);
        let front = game.in_front();
        game.saw();
        real_click(volume, &[bar.input(), game.window]);
        let (raw, clicks) = game.saw();
        let muted = done(&bar.status()) - before;
        go(away);
        wait(300);
        results.push(json!({
            "holdFocus": true, "game in front": front, "game saw raw": raw, "game saw clicks": clicks,
            "bar muted": muted, "focus given back": game.in_front(),
            "minimized": unsafe { IsIconic(game.window) }.as_bool(),
        }));
    }
    assert!(bar.ask(&["set", "bar.holdFocus", "false"]).0);
    // Everything goes through, and the island fades meanwhile.
    assert!(bar.ask(&["click-through", "on"]).0);
    bar.until("click-through", |s| s["clickThrough"] == true);
    {
        let game = Game::start(rect, false);
        let before = done(&bar.status());
        go(volume);
        wait(150);
        let faded = bar.status()["faded"].clone();
        game.saw();
        real_click(volume, &[bar.input(), game.window]);
        let (raw, clicks) = game.saw();
        go(away);
        let start = Instant::now();
        while !bar.status()["faded"].is_null() && start.elapsed() < Duration::from_secs(3) {
            wait(20);
        }
        results.push(json!({
            "clickThrough": true, "faded": faded, "game saw raw": raw, "game saw clicks": clicks,
            "bar muted": done(&bar.status()) - before, "back after ms": start.elapsed().as_millis() as u64,
        }));
    }
    for result in &results {
        println!("{result}");
    }
    println!("{}", bar.log());
    let of = |index: usize, name: &str| results[index][name].clone();
    // The bar gets the click and the game no message of it, but one that has the focus reads it from the mouse.
    assert_eq!(
        (of(0, "bar muted"), of(0, "game saw clicks")),
        (json!(1), json!(0))
    );
    assert_eq!(of(0, "game saw raw"), 1);
    assert_eq!(
        (of(1, "key muted"), of(3, "key muted")),
        (json!(1), json!(1))
    );
    assert_eq!(
        (of(4, "game saw raw"), of(4, "bar muted")),
        (json!(0), json!(1))
    );
    assert_eq!(of(4, "focus given back"), true);
    assert_eq!(
        (of(5, "game saw clicks"), of(5, "bar muted")),
        (json!(1), json!(0))
    );
    assert!(!of(5, "faded").is_null() && of(5, "back after ms").as_u64().unwrap() < 500);
}

#[test]
fn clicks_stop_on_the_bar_or_go_through() {
    let _alone = alone();
    let (name, _) = monitor();
    let glazewm = std::env::temp_dir().join(format!("quartz-keys-{}.yaml", std::process::id()));
    fs::write(
        &glazewm,
        "keybindings:\n  - commands: ['close']\n    bindings: ['f15']\n",
    )
    .unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let bar = Running::start(
        listener.local_addr().unwrap().port(),
        &[
            ("QUARTZ_PRETEND", "pointer"),
            ("GLAZEWM_CONFIG_PATH", glazewm.to_str().unwrap()),
            ("QUARTZ_PLAYING", PLAYING),
        ],
    );
    let mut glaze = server::Client::accept(&listener);
    glaze.greet();
    glaze.send(&server::monitors(&name, &["1"], "1"));
    bar.until("the bar", |s| {
        s["glazewm"] == true
            && s["islands"].as_array().unwrap().len() == 3
            && !s["volume"]["percent"].is_null()
    });
    let status = bar.settled();
    let input = bar.input();
    let left = numbers(&status["window"])[0];
    let volume = bar.middle(Some("volume"));
    let send = |message, wparam: usize, x: i32| unsafe {
        let at = LPARAM((x - left) as isize & 0xffff);
        PostMessageW(Some(input), message, WPARAM(wparam), at).unwrap();
    };

    let spots = [bar.middle(None), volume];
    let through = |on: bool| {
        bar.until("click-through", |s| {
            s["clickThrough"] == on && s["beside"]["through"].is_array() == on
        })
    };
    // The number is how Windows says that the key was pressed.
    let main = bar.main();
    let key = |number| unsafe {
        PostMessageW(Some(main), WM_HOTKEY, WPARAM(number), LPARAM(0)).unwrap();
    };

    let tip = |s: &Value| s["tip"].as_str().unwrap_or_default().to_owned();

    if run_part("tips") {
        // It gives way under a click, does it once the button is up, and has no tips of its own.
        send(WM_MOUSEMOVE, 0, volume.0);
        wait(700);
        assert!(bar.status()["tip"].is_null());
        send(WM_LBUTTONDOWN, 1, volume.0);
        let status = bar.until("a press", |s| s["pressed"].is_string());
        assert!(
            status["flyout"].is_null(),
            "it acts before the button is up"
        );
        send(WM_LBUTTONUP, 0, volume.0);
        bar.until("the click", |s| s["flyout"]["kind"] == "Volume and devices");
        send(WM_LBUTTONDOWN, 1, volume.0);
        send(WM_LBUTTONUP, 0, volume.0);
        bar.until("another click", |s| s["flyout"].is_null());
        send(WM_MBUTTONDOWN, 16, volume.0);
        bar.until("the middle button", |s| {
            s["pretended"] == json!(["keys.mute"])
        });
        // Let go somewhere else, it isn't a click.
        send(WM_LBUTTONDOWN, 1, volume.0);
        send(WM_LBUTTONUP, 0, left + 2);
        let status = bar.until("no press", |s| s["pressed"].is_null());
        assert!(status["flyout"].is_null() && done(&status) == 1);
        send(WM_MOUSEMOVE, 0, volume.0);
        send(WM_MOUSEWHEEL, 120 << 16, volume.0);
        bar.until("the wheel", |s| s["pretended"][1] == "wheel");
        send(WM_MOUSELEAVE, 0, 0);
        // The right button opens the settings from anywhere on the bar, and so does the button for that.
        for (x, right) in [(volume.0, true), (bar.middle(Some("gear")).0, false)] {
            send(WM_MOUSEMOVE, 0, x);
            if right {
                send(WM_RBUTTONUP, 0, x);
            } else {
                send(WM_LBUTTONDOWN, 1, x);
                send(WM_LBUTTONUP, 0, x);
            }
            let status = bar.until("the settings", |s| !s["settings"].is_null());
            let window = handle(&status["settings"]["window"]);
            unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap() };
            bar.until("no settings", |s| s["settings"].is_null());
        }
        send(WM_MOUSELEAVE, 0, 0);
        // Alt+F4 doesn't end the bar.
        send(WM_SYSCOMMAND, SC_CLOSE as usize, 0);
        bar.status();
    }

    if run_part("beside") {
        windows_player_and_clock(&bar, &mut glaze, &name, &send);
    }

    if run_part("through") {
        // Every click goes through, whichever way that's asked for.
        // The feeler of this bar, as whoever uses this PC may run a bar too.
        let feeler = || {
            let mut window = None;
            loop {
                let next =
                    unsafe { FindWindowExW(None, window, w!("Quartz.Bar.Feeler"), None) }.ok()?;
                window = Some(next);
                let mut process = 0;
                unsafe { GetWindowThreadProcessId(next, Some(&mut process)) };
                if process == bar.process.id() {
                    return window;
                }
            }
        };
        assert_eq!(spots.map(at), [input; 2]);
        assert!(feeler().is_none());
        assert!(bar.ask(&["click-through", "on"]).0);
        assert!(tip(&through(true)).is_empty());
        assert!(spots.map(at).iter().all(|window| *window != input));
        assert!(feeler().is_some());
        bar.set("bar.hoverFade", "off");
        bar.soon("nothing over the bar, as it isn't needed", || {
            feeler().is_none()
        });
        let file = || fs::read_to_string(bar.home.join("config.json")).unwrap();
        assert!(file().contains("clickThrough"));
        key(CLICK_THROUGH);
        assert!(tip(&through(false)).is_empty());
        // What's changed in the program counts until it's in the file.
        bar.until("it saved", |s| s["saved"] == true);
        assert_eq!(spots.map(at), [input; 2]);
        bar.set("bar.hoverFade", "always");
        send(WM_MOUSEMOVE, 0, volume.0);
        bar.until("a faded island", |s| s["faded"].is_number());
        send(WM_MOUSELEAVE, 0, 0);
        bar.until("no faded island", |s| s["faded"].is_null());
        assert!(!bar.ask(&["click-through", "maybe"]).0);
    }

    if run_part("hidden") {
        // Hidden, there's nothing to see or to click, and nothing runs.
        let show = handle(&bar.status()["show"]);
        let visible = |window| unsafe { IsWindowVisible(window) }.as_bool();
        key(TOGGLE_BAR);
        bar.until("it hidden", |s| s["hidden"] == true);
        bar.soon("no windows", || !visible(show) && !visible(input));
        assert!(bar.ask(&["show"]).0);
        bar.until("it back", |s| s["hidden"] == false);
        bar.soon("both windows", || visible(show) && visible(input));
        assert_eq!(spots.map(at), [input; 2]);
        // To the other side and back.
        let top = || numbers(&bar.status()["window"])[1];
        let before = top();
        key(MOVE_BAR);
        bar.soon("it at the other side", || (top() - before).abs() > 300);
        key(MOVE_BAR);
        bar.soon("it back where it was", || top() == before);
        bar.settled();
        assert!(bar.ask(&["hide"]).0);
        assert!(bar.ask(&["click-through", "on"]).0);
        through_while_hidden(&bar);

        // Starting it again brings back the bar and its settings, from where clicks can be had again.
        assert!(bar.ask(&[]).0);
        bar.until("both", |s| s["hidden"] == false && !s["settings"].is_null());
        bar.click("page layout");
        bar.until("the page", |s| s["settings"]["page"] == "layout");
        bar.click("bar.clickThrough");
        through(false);
    }

    if run_part("keys") {
        if bar.status()["settings"].is_null() {
            assert!(bar.ask(&["settings"]).0);
            bar.until("the settings", |s| !s["settings"].is_null());
        }
        keys_are_recorded_and_checked(&bar, &mut glaze);
    }
    _ = fs::remove_file(&glazewm);
    assert!(bar.ask(&["quit"]).0);
    let log = bar.log();
    assert!(!log.contains("failed") && !log.contains("crashed"), "{log}");
}

/// What `QUARTZ_PLAYING` has the bar show, in place of the real player.
const PLAYING: &str =
    r#"{"app": "", "title": "A song", "artist": "Someone", "position": 60, "end": 200}"#;

/// What's beside the workspaces, how far the player is, and the date, which all answer to the mouse.
fn windows_player_and_clock(
    bar: &Running,
    glaze: &mut server::Client,
    monitor: &str,
    send: &dyn Fn(u32, usize, i32),
) {
    // Explorer's window for the desktop is always there. The last one has the focus.
    let shell = unsafe { GetShellWindow() }.0 as isize;
    let windows = |count: usize| -> Vec<String> {
        let window = |number| server::window(&format!("w{number}"), shell, number == count);
        (1..=count).map(window).collect()
    };
    glaze.send(&server::with_windows(monitor, "horizontal", &windows(3)));
    glaze.send(&server::modes(&["resize"]));
    glaze.send(&server::paused(true));
    let there = |s: &Value, windows: usize| {
        s["beside"]["windows"].as_array().unwrap().len() == windows && s["icons"] == windows
    };
    bar.until("the icons, a mode and the pause", |s| {
        there(s, 3) && s["modes"] == json!(["resize"]) && s["paused"] == true
    });
    let status = bar.settled();
    let middle = |place: &Value| {
        let number = |index: usize| place[index].as_f64().unwrap();
        (number(0) + number(1) / 2.0) as i32
    };
    let click = |place: &Value| {
        send(WM_LBUTTONDOWN, 1, middle(place));
        send(WM_LBUTTONUP, 0, middle(place));
    };
    let beside = &status["beside"];
    click(&beside["windows"][1]);
    assert_eq!(glaze.next(), "command focus --container-id w2");
    click(&beside["words"][0]);
    assert_eq!(
        glaze.next(),
        "command wm-disable-binding-mode --name resize"
    );
    // No mode, and a window less.
    glaze.send(&server::with_windows(monitor, "vertical", &windows(2)));
    glaze.send(&server::modes(&[]));
    glaze.send(&server::paused(false));
    bar.until("less beside", |s| {
        there(s, 2) && s["beside"]["words"] == json!([]) && s["beside"]["paused"].is_null()
    });

    // The wheel changes to another player. That the time goes on by itself is a test in core.
    let time = bar.status()["media"]["time"].clone();
    assert!(time.as_str().unwrap().ends_with("/3:20"), "{time}");
    let player = bar.middle(Some("media")).0;
    let count = done(&bar.status());
    send(WM_MOUSEMOVE, 0, player);
    send(WM_MOUSEWHEEL, 120 << 16, player);
    bar.until("another player", |s| {
        s["pretended"][count] == "another player"
    });
    // One other look. That it goes through all of them is a test of the player.
    bar.set("media.style", "pill");
    bar.until("pill", |s| s["media"]["style"] == "pill");

    // The clock counts the hours as asked.
    for (use24h, twelve) in [("false", true), ("true", false)] {
        bar.set("clock.use24h", use24h);
        bar.until(use24h, |s| {
            let clock = s["clock"]["text"].as_str().unwrap();
            ["AM", "PM"].iter().any(|half| clock.contains(half)) == twelve
        });
    }
    glaze.send(&server::monitors(monitor, &["1"], "1"));
    bar.until("nothing beside", |s| there(s, 0));
    bar.settled();
    send(WM_MOUSELEAVE, 0, 0);
}

fn through_while_hidden(bar: &Running) {
    bar.until("both at once", |s| {
        s["clickThrough"] == true && s["hidden"] == true
    });
    assert!(bar.status()["tip"].is_null(), "it speaks from nowhere");
}

fn keys_are_recorded_and_checked(bar: &Running, glaze: &mut server::Client) {
    let before = done(&bar.status());
    // GlazeWM's key for clicking through goes there and back at once, so each time is a switch. What it says first is only
    // how things stand.
    glaze.send(&server::modes(&[]));
    for on in [true, false] {
        glaze.send(&server::modes(&["ct"]));
        glaze.send(&server::modes(&[]));
        bar.until("GlazeWM's click-through", |s| s["clickThrough"] == on);
    }
    bar.click("page keys");
    bar.until("the keys", |s| s["settings"]["page"] == "keys");
    let window = bar.settings();
    let press = |key: VIRTUAL_KEY| unsafe {
        PostMessageW(Some(window), WM_KEYDOWN, WPARAM(key.0.into()), LPARAM(0)).unwrap();
        let up = LPARAM(0xc000_0000u32 as i32 as isize);
        PostMessageW(Some(window), WM_KEYUP, WPARAM(key.0.into()), up).unwrap();
    };
    let record = |path: &str, key: VIRTUAL_KEY| {
        bar.click(&format!("{path}=record"));
        bar.until("it waiting", |s| s["settings"]["recording"] == path);
        press(key);
    };
    let says = |s: &Value, path: &str| s["settings"]["keys"][path].clone();
    let text = |path: &str, wanted: &str| {
        bar.until(wanted, |s| {
            says(s, path)["text"] == wanted && s["settings"]["recording"].is_null()
        })
    };
    // Whether someone else has it, which is only known by asking for it.
    let free = |key: VIRTUAL_KEY| unsafe {
        let got = RegisterHotKey(None, 77, MOD_NOREPEAT, key.0.into()).is_ok();
        if got {
            _ = UnregisterHotKey(None, 77);
        }
        got
    };

    // Set, it's Windows' to watch for.
    assert!(free(VK_F16), "someone has F16, which this test needs");
    record("keys.mute", VK_F16);
    text("keys.mute", "F16");
    bar.soon("it taken", || !free(VK_F16));
    unsafe { PostMessageW(Some(bar.main()), WM_HOTKEY, WPARAM(MUTE), LPARAM(0)).unwrap() };
    bar.until("the mute", |s| {
        done(s) == before + 1 && s["pretended"][before] == "keys.mute"
    });

    // These belong to the recording, not to the page.
    record("keys.next", VK_ESCAPE);
    text("keys.next", "Set a key");
    record("keys.next", VK_A);
    let status = bar.until("why not", |s| says(s, "keys.next")["line"].is_string());
    assert_eq!(status["settings"]["recording"], "keys.next", "{status:#}");
    press(VK_TAB);
    let status = text("keys.next", "Set a key");
    assert_eq!(status["settings"]["page"], "keys");

    // Twice the same, someone else's, and one GlazeWM keeps.
    record("keys.next", VK_F16);
    let problem = |path: &str, part: &str| {
        bar.until(part, |s| {
            s["keyProblems"][path]
                .as_str()
                .is_some_and(|p| p.contains(part))
                && says(s, path)["line"] == s["keyProblems"][path]
        })
    };
    let twice = text("keys.next", "F16");
    assert!(twice["keyProblems"]["keys.next"].is_string());
    unsafe { RegisterHotKey(None, 78, MOD_NOREPEAT, VK_F17.0.into()).unwrap() };
    record("keys.next", VK_F17);
    let taken = text("keys.next", "F17");
    assert!(taken["keyProblems"]["keys.next"].is_string());
    unsafe { _ = UnregisterHotKey(None, 78) };
    record("keys.next", VK_F15);
    problem("keys.next", "GlazeWM");

    // Taken away with the cross or a key, and back with an undo.
    bar.click("keys.next=clear");
    text("keys.next", "Set a key");
    record("keys.mute", VK_BACK);
    text("keys.mute", "Set a key");
    bar.soon("it free again", || free(VK_F16));
    bar.click("page config");
    bar.until("config", |s| s["settings"]["page"] == "config");
    bar.click("Undo the last change");
    bar.soon("an undo that brings the key back", || !free(VK_F16));
    bar.click("Start over");
    bar.soon("starting over take it away", || free(VK_F16));

    // With the keyboard alone.
    bar.click("page keys");
    bar.until("the keys", |s| s["settings"]["page"] == "keys");
    press(VK_TAB);
    press(VK_TAB);
    press(VK_RETURN);
    let status = bar.until("a recording", |s| s["settings"]["recording"].is_string());
    let first = status["settings"]["recording"].as_str().unwrap().to_owned();
    press(VK_F16);
    text(&first, "F16");
    press(VK_DELETE);
    text(&first, "Set a key");
    let [x, y, _, _] = bar.place(&format!("{first}=record"));
    press(VK_SPACE);
    bar.until("a recording", |s| s["settings"]["recording"].is_string());
    // A click anywhere else is done with it.
    click_at(window, x - 60, y + 5);
    bar.until("no recording", |s| s["settings"]["recording"].is_null());
}

#[path = "../../platform/tests/server/mod.rs"]
mod server;
