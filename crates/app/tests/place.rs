//! The settings window itself: that it opens on the monitor with the pointer, and stays light while it's used without a break.
//! Here it leaves the focus alone.

mod common;

use common::*;
use windows::Win32::{
    Foundation::*,
    UI::{
        Input::KeyboardAndMouse::{INPUT, INPUT_MOUSE, SendInput},
        Shell::ExtractIconExW,
        WindowsAndMessaging::*,
    },
};
use windows_core::{BOOL, HSTRING, w};

fn pointer() -> POINT {
    let mut at = POINT::default();
    unsafe { GetCursorPos(&mut at).unwrap() };
    at
}

fn middle(window: HWND) -> POINT {
    let mut at = RECT::default();
    unsafe { GetWindowRect(window, &mut at).unwrap() };
    POINT {
        x: (at.left + at.right) / 2,
        y: (at.top + at.bottom) / 2,
    }
}

#[test]
fn the_settings_come_to_the_pointer() {
    let _alone = alone();
    let bar = Running::start(
        1,
        &[
            ("QUARTZ_PRETEND", "pointer"),
            ("QUARTZ_SETTINGS_MONITOR", "pointer"),
        ],
    );
    bar.until("the bar", |s| !s["islands"].is_null());
    let screens = screens();
    let on = |at: POINT| {
        let has = |rect: &RECT| {
            (rect.left..rect.right).contains(&at.x) && (rect.top..rect.bottom).contains(&at.y)
        };
        screens.iter().position(|screen| has(&screen.rect))
    };
    let front = unsafe { GetForegroundWindow() };
    // Whoever uses this PC may be going to another monitor meanwhile.
    let comes = |what: &str| {
        bar.soon(what, || {
            let before = on(pointer());
            assert!(bar.ask(&["settings"]).0);
            bar.until("the settings", |s| !s["settings"].is_null());
            before == on(pointer()) && on(middle(bar.settings())) == before
        });
    };
    comes("it by the pointer");
    let window = bar.settings();
    let stays = middle(window);
    let put = |x: i32, y: i32| unsafe {
        SetWindowPos(
            window,
            None,
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
        .unwrap()
    };
    // Any monitor but the one it opened on, wherever the pointer has gone since.
    if let Some(other) = (0..screens.len()).find(|index| Some(*index) != on(stays)) {
        let RECT { left, top, .. } = screens[other].rect;
        // A window manager can't take a new one to where it has the focus, but someone who drags it can.
        put(left + 20, top + 20);
        bar.soon("it back by itself", || on(middle(window)) == on(stays));
        unsafe { SendMessageW(window, WM_ENTERSIZEMOVE, None, None) };
        put(left + 20, top + 20);
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert_eq!(on(middle(window)), Some(other), "it can be dragged away");
        comes("it by the pointer again");
        assert_eq!(bar.settings(), window);
    }

    // On the same monitor it stays where it was put.
    let now = middle(window);
    let mut at = RECT::default();
    unsafe { GetWindowRect(window, &mut at).unwrap() };
    put(at.left - 30, at.top - 10);
    assert!(bar.ask(&["settings"]).0);
    bar.settled();
    if on(pointer()) == on(now) {
        assert_eq!(middle(window).x, now.x - 30);
    }
    assert_ne!(
        unsafe { GetForegroundWindow() },
        window,
        "a test took the focus from {front:?}"
    );
    assert!(!bar.log().contains("failed"), "{}", bar.log());
}

#[test]
fn what_has_faded_out_goes_even_during_input_without_a_break() {
    let _alone = alone();
    let bar = Running::start(
        1,
        &[
            ("QUARTZ_PRETEND", "pointer"),
            ("QUARTZ_SETTINGS_MONITOR", "pointer"),
        ],
    );
    bar.until("the bar", |s| !s["islands"].is_null());
    assert!(bar.ask(&["settings"]).0);
    bar.until("the settings", |s| !s["settings"].is_null());
    let window = bar.settings();
    let tabs = ["page appearance", "page layout"].map(|name| bar.place(name));
    let mut most = 0;
    // Lighting one tab after the other, as going through all the pages would keep the graphics card busy.
    for round in 0..80 {
        let [x, y, width, height] = tabs[round % 2];
        let at = ((y + height / 2) as isize) << 16 | (x + width / 2) as isize;
        unsafe { PostMessageW(Some(window), WM_MOUSEMOVE, WPARAM(0), LPARAM(at)).unwrap() };
        std::thread::sleep(std::time::Duration::from_millis(25));
        if round % 10 == 9 {
            most = most.max(bar.status()["leaving"].as_u64().unwrap());
        }
    }
    assert!((1..50).contains(&most), "{most} were there at once");
    bar.until("all of them gone", |s| s["leaving"] == 0);
}

/// The windows of a program that can be seen, with their titles and extended styles.
fn windows_of(pid: u32) -> Vec<(HWND, String, WINDOW_EX_STYLE)> {
    unsafe extern "system" fn each(window: HWND, list: LPARAM) -> BOOL {
        unsafe { (*(list.0 as *mut Vec<HWND>)).push(window) };
        TRUE
    }
    let mut all: Vec<HWND> = Vec::new();
    unsafe { EnumWindows(Some(each), LPARAM(&raw mut all as isize)).unwrap() };
    all.retain(|window| {
        let mut owner = 0;
        unsafe { GetWindowThreadProcessId(*window, Some(&mut owner)) };
        owner == pid && unsafe { IsWindowVisible(*window) }.as_bool()
    });
    let about = |window: HWND| {
        let mut text = [0; 128];
        let length = unsafe { GetWindowTextW(window, &mut text) }.max(0) as usize;
        let style = unsafe { GetWindowLongW(window, GWL_EXSTYLE) } as u32;
        (
            window,
            String::from_utf16_lossy(&text[..length]),
            WINDOW_EX_STYLE(style),
        )
    };
    all.into_iter().map(about).collect()
}

/// Takes the focus for about two seconds, and fills the main monitor with an empty window for one of them.
#[test]
fn opened_by_someone_the_settings_come_to_the_front_with_a_button_on_the_taskbar() {
    let _alone = alone();
    let front = || unsafe { GetForegroundWindow() };
    let before = front();
    let more = [
        ("QUARTZ_PRETEND", "pointer"),
        ("QUARTZ_SETTINGS_MONITOR", "pointer"),
        ("QUARTZ_SETTINGS", "focus"),
        ("QUARTZ_FLYOUTS", "quiet"),
    ];
    let bar = Running::start(1, &more);
    bar.until("the bar", |s| !s["volume"]["percent"].is_null());
    bar.settled();
    // A flyout and the bar aren't on the taskbar or in Alt+Tab.
    unsafe { PostMessageW(Some(bar.main()), WM_HOTKEY, WPARAM(10), LPARAM(0)) }.unwrap();
    let flyout = handle(&bar.until("the flyout", |s| !s["flyout"].is_null())["flyout"]["handle"]);
    let shown = windows_of(bar.process.id());
    assert!(shown.iter().any(|(window, ..)| *window == flyout));
    for (_, title, style) in &shown {
        assert!(
            style.contains(WS_EX_TOOLWINDOW) && !style.contains(WS_EX_APPWINDOW),
            "{title}: {style:?}"
        );
    }

    // As the key does it, and then a second start.
    unsafe { PostMessageW(Some(bar.main()), WM_HOTKEY, WPARAM(3), LPARAM(0)) }.unwrap();
    bar.until("the settings", |s| !s["settings"].is_null());
    let window = bar.settings();
    let comes = |what: &str| bar.soon(what, || front() == window);
    comes("it in front");
    let shown = windows_of(bar.process.id());
    let style = shown.iter().find(|(one, ..)| *one == window).unwrap().2;
    assert!(
        style.contains(WS_EX_APPWINDOW) && !style.contains(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE),
        "{style:?}"
    );
    let normal = unsafe { GetWindowLongW(window, GWL_STYLE) } as u32;
    assert_ne!(normal & WS_MINIMIZEBOX.0, 0);
    for size in [ICON_SMALL, ICON_BIG] {
        let icon = unsafe { SendMessageW(window, WM_GETICON, Some(WPARAM(size as usize)), None) };
        assert_ne!(icon.0, 0, "no logo");
    }
    let exe = HSTRING::from(env!("CARGO_BIN_EXE_quartz"));
    // The program's, and one for each theme.
    let logos = 1 + quartz_core::presets::PRESETS.len() as u32;
    assert_eq!(unsafe { ExtractIconExW(&exe, -1, None, None, 0) }, logos);
    let keyboard = || unsafe {
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        GetGUIThreadInfo(GetWindowThreadProcessId(window, None), &mut info).unwrap();
        info.hwndFocus
    };
    bar.soon("the keyboard on it", || keyboard() == window);

    unsafe { _ = ShowWindow(window, SW_MINIMIZE) };
    bar.soon("it minimized", || unsafe { IsIconic(window) }.as_bool());
    bar.soon("another window in front of a minimized one", || {
        front() != window
    });
    unsafe { PostMessageW(Some(bar.main()), WM_HOTKEY, WPARAM(3), LPARAM(0)) }.unwrap();
    comes("it back from the taskbar");
    // Windows has it in front a moment before it stops being minimized.
    bar.soon("it whole", || !unsafe { IsIconic(window) }.as_bool());

    let cover = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("Static"),
            w!("Quartz test: in the way"),
            WS_POPUP | WS_CAPTION | WS_VISIBLE,
            0,
            0,
            400,
            300,
            None,
            None,
            None,
            None,
        )
        .unwrap()
    };
    unsafe {
        let at = pointer();
        SetWindowPos(cover, None, at.x - 50, at.y - 50, 0, 0, SWP_NOSIZE).unwrap();
        _ = ShowWindow(cover, SW_MAXIMIZE);
    }
    bar.soon("something else in front", || unsafe {
        // A move by nothing, as only who got input last may come to the front. Someone at the mouse can get in between.
        let nothing = INPUT {
            r#type: INPUT_MOUSE,
            ..Default::default()
        };
        SendInput(&[nothing], size_of::<INPUT>() as i32);
        _ = SetForegroundWindow(cover);
        front() == cover
    });
    assert!(bar.ask(&["settings"]).0);
    comes("it before a maximized window");
    bar.soon("the keyboard on it", || keyboard() == window);
    unsafe {
        DestroyWindow(cover).unwrap();
        _ = SetForegroundWindow(before);
    }
    assert!(
        !bar.log().contains("without the focus") && !bar.log().contains("failed"),
        "{}",
        bar.log()
    );
}
