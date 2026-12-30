//! Islands that follow what's behind them, over a stand-in window that turns light and dark. It never takes the focus.

mod common;

use common::{Running, alone, click_at, handle, numbers};
use serde_json::{Value, json};
use std::{
    cell::Cell,
    sync::{
        Mutex,
        atomic::{AtomicU32, Ordering::SeqCst},
        mpsc,
    },
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
    UI::{HiDpi::*, WindowsAndMessaging::*},
};
use windows_core::w;

/// The greys of the left and the right half, and where the halves meet from the left of the window.
static LEFT: AtomicU32 = AtomicU32::new(0);
static RIGHT: AtomicU32 = AtomicU32::new(0);
static MIDDLE: AtomicU32 = AtomicU32::new(0);
/// Places in the window with a grey of their own.
static SPOTS: Mutex<Vec<(RECT, u32)>> = Mutex::new(Vec::new());

const LIGHT: u32 = 0xf4;
const DARK: u32 = 0x10;

struct Page {
    window: HWND,
    thread: u32,
    /// The bar's window, which it stays right behind.
    below: HWND,
}

impl Page {
    fn open(rect: RECT, below: HWND) -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || unsafe {
            _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let instance = GetModuleHandleW(None).unwrap().into();
            let class = WNDCLASSW {
                lpfnWndProc: Some(page),
                hInstance: instance,
                lpszClassName: w!("Quartz.Test.Page"),
                ..Default::default()
            };
            RegisterClassW(&class);
            // Topmost like the bar, or a window of whoever uses the PC would cover it at the next click there. Only
            // one that's made that way is sure to be: asked later, Windows may leave it under the window with the focus.
            let window = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
                class.lpszClassName,
                w!("A stand-in for a page"),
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
            tx.send((window.0 as isize, GetCurrentThreadId())).unwrap();
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                DispatchMessageW(&message);
            }
            _ = DestroyWindow(window);
        });
        let (window, thread) = rx.recv().unwrap();
        let page = Self {
            window: HWND(window as *mut _),
            thread,
            below,
        };
        page.show(true);
        page
    }

    fn show(&self, on: bool) {
        let how = if on { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
        let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | how;
        unsafe { SetWindowPos(self.window, Some(self.below), 0, 0, 0, 0, flags).unwrap() };
        let more = WINDOW_EX_STYLE(unsafe { GetWindowLongW(self.window, GWL_EXSTYLE) } as u32);
        assert!(more.contains(WS_EX_TOPMOST), "it can be covered");
    }

    /// All of it in a grey of its own.
    fn all(&self, grey: u32) {
        unsafe {
            SetWindowLongPtrW(self.window, GWLP_USERDATA, grey as isize);
            _ = InvalidateRect(Some(self.window), None, false);
        }
    }

    fn put(&self, (x, y): (i32, i32)) {
        let flags = SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSIZE;
        unsafe { SetWindowPos(self.window, None, x, y, 0, 0, flags).unwrap() };
    }

    fn paint(&self, left: u32, right: u32) {
        LEFT.store(left, SeqCst);
        RIGHT.store(right, SeqCst);
        unsafe { _ = InvalidateRect(Some(self.window), None, false) };
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        unsafe { _ = PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
        std::thread::sleep(Duration::from_millis(100));
    }
}

extern "system" fn page(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message != WM_PAINT {
        return unsafe { DefWindowProcW(window, message, wparam, lparam) };
    }
    unsafe {
        let mut paint = PAINTSTRUCT::default();
        let canvas = BeginPaint(window, &mut paint);
        let mut all = RECT::default();
        _ = GetClientRect(window, &mut all);
        let own = GetWindowLongPtrW(window, GWLP_USERDATA) as u32;
        if own != 0 {
            let brush = CreateSolidBrush(COLORREF(own * 0x010101));
            FillRect(canvas, &all, brush);
            _ = DeleteObject(brush.into());
            _ = EndPaint(window, &paint);
            return LRESULT(0);
        }
        let middle = MIDDLE.load(SeqCst) as i32;
        for (grey, half) in [
            (
                &LEFT,
                RECT {
                    right: middle,
                    ..all
                },
            ),
            (
                &RIGHT,
                RECT {
                    left: middle,
                    ..all
                },
            ),
        ] {
            let brush = CreateSolidBrush(COLORREF(grey.load(SeqCst) * 0x010101));
            FillRect(canvas, &half, brush);
            _ = DeleteObject(brush.into());
        }
        for (spot, grey) in SPOTS.lock().unwrap().iter() {
            let brush = CreateSolidBrush(COLORREF(grey * 0x010101));
            FillRect(canvas, spot, brush);
            _ = DeleteObject(brush.into());
        }
        _ = EndPaint(window, &paint);
    }
    LRESULT(0)
}

const OVER_LIGHT: &str = "tau-light";
const OVER_DARK: &str = "tau";

/// Something flashed, and that isn't to be seen on the bar at any time after.
fn never_all_light(bar: &Running) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(600) {
        let status = bar.status();
        let light = [1, 2].map(|at| status["themes"][at] == OVER_LIGHT);
        assert_ne!(light, [true; 2], "after {:?}", start.elapsed());
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn islands_follow_what_is_behind_them() {
    let _alone = alone();
    let bar = Running::start(1, &[("QUARTZ_PRETEND", "pointer")]);
    let status = bar.until("the islands", |s| {
        s["islands"].as_array().is_some_and(|i| i.len() == 2) && !s["volume"]["percent"].is_null()
    });
    let islands: Vec<_> = {
        let status = bar.settled();
        let all = status["islands"].as_array().unwrap().iter();
        all.map(numbers).collect()
    };
    let (first, last) = (islands[0], islands[1]);
    let rect = RECT {
        left: first[0] - 60,
        top: first[1] - 40,
        right: last[0] + last[2] + 60,
        bottom: first[1] + first[3] + 8,
    };
    MIDDLE.store(
        ((first[0] + first[2] + last[0]) / 2 - rect.left) as u32,
        SeqCst,
    );
    let page = Page::open(rect, handle(&status["show"]));
    assert_ne!(unsafe { GetForegroundWindow() }, page.window);
    // Without GlazeWM there's no first island, and these two are the middle and the right one.
    let themes = |s: &Value| [s["themes"][1].clone(), s["themes"][2].clone()];
    let see = |what: &str, wanted: [&str; 2]| {
        bar.until(what, |s| themes(s) == wanted.map(|name| json!(name)))
    };
    assert_eq!(themes(&status), [json!("tau"), json!("tau")]);

    page.paint(LIGHT, LIGHT);
    let recording = bar.record("repainting with what's behind");
    bar.set("theme.adaptive", "true");
    let status = see("the light theme", [OVER_LIGHT; 2]);
    assert!(
        status["lightness"][1].as_f64().unwrap() > 90.0,
        "{status:#}"
    );

    // Half of the page itself turns dark, and only one island with it.
    page.paint(DARK, LIGHT);
    see("one of each", [OVER_DARK, OVER_LIGHT]);

    // A flash in a film changes nothing. That several in a row don't either is a test in core.
    page.paint(LIGHT, LIGHT);
    std::thread::sleep(Duration::from_millis(40));
    page.paint(DARK, LIGHT);
    never_all_light(&bar);

    // It moves so that the other half is behind, without drawing itself.
    let slide = |by: i32| unsafe {
        let flags = SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSIZE;
        SetWindowPos(page.window, None, rect.left + by, rect.top, 0, 0, flags).unwrap();
    };
    slide((last[0] - first[0]).min(rect.right - rect.left - 80));
    bar.until("the dark half behind the last", |s| {
        s["themes"][2] == OVER_DARK
    });

    // It goes, and comes back to its place with other colours.
    page.show(false);
    slide(0);
    page.paint(LIGHT, DARK);
    page.show(true);
    see("it back in front", [OVER_LIGHT, OVER_DARK]);

    // Only what's right behind an island counts, not what's around it.
    for (behind, around, theme) in [(LIGHT, DARK, OVER_LIGHT), (DARK, LIGHT, OVER_DARK)] {
        *SPOTS.lock().unwrap() = [first, last]
            .map(|[x, y, width, height]| {
                let (left, top) = (x - rect.left, y - rect.top);
                let (right, bottom) = (left + width, top + height);
                let spot = RECT {
                    left,
                    top,
                    right,
                    bottom,
                };
                (spot, behind)
            })
            .into();
        page.paint(around, around);
        see("only what's right behind", [theme; 2]);
    }
    SPOTS.lock().unwrap().clear();

    // The threshold, other themes and the glass skin.
    page.paint(0x90, 0x90);
    see("a light grey", [OVER_LIGHT; 2]);
    bar.set("theme.adaptiveThreshold", "80");
    see("a dark grey", [OVER_DARK; 2]);
    bar.set("theme.preset", "nord");
    see("nord", ["nord"; 2]);
    assert!(bar.ask(&["skin", "glass"]).0);
    bar.until("it in glass", |s| {
        s["skin"] == "glass" && themes(s) == [json!("nord"), json!("nord")]
    });

    // Hidden it looks at nothing, and shown it does again.
    assert!(bar.ask(&["hide"]).0);
    page.paint(DARK, LIGHT);
    assert!(bar.ask(&["show"]).0);
    see("what changed meanwhile", ["nord", "nord-light"]);
    recording.finish();
    bar.set("theme.adaptive", "false");
    see("the usual theme", ["nord"; 2]);
    assert!(unsafe { IsWindow(Some(handle(&bar.status()["show"]))) }.as_bool());
    assert!(bar.ask(&["quit"]).0);
    let log = bar.log();
    assert!(!log.contains("failed") && !log.contains("be seen"), "{log}");
}

#[test]
fn a_whole_bar_goes_by_what_is_behind_all_of_it() {
    let _alone = alone();
    let bar = Running::start(9, &[("QUARTZ_PRETEND", "pointer")]);
    bar.until("the islands", |s| {
        s["islands"].as_array().is_some_and(|i| i.len() == 2) && !s["volume"]["percent"].is_null()
    });
    let status = bar.settled();
    let [first, last] = [0, 1].map(|at| numbers(&status["islands"][at]));
    let rect = RECT {
        left: first[0] - 60,
        top: first[1] - 40,
        right: last[0] + last[2] + 60,
        bottom: first[1] + first[3] + 8,
    };
    let middle = (first[0] + first[2] + last[0]) / 2 - rect.left;
    MIDDLE.store(middle as u32, SeqCst);
    let page = Page::open(rect, handle(&status["show"]));
    page.paint(LIGHT, DARK);
    let themes = |s: &Value| [s["themes"][1].clone(), s["themes"][2].clone()];
    let see = |what: &str, wanted: [&str; 2]| {
        bar.until(what, |s| themes(s) == wanted.map(|name| json!(name)))
    };

    bar.set("theme.adaptive", "true");
    let status = see("one of each", [OVER_LIGHT, OVER_DARK]);
    bar.picture("each");
    // The widths decide what the average is, so the threshold is put to either side of it.
    let light = |at: usize| status["lightness"][at].as_f64().unwrap();
    let (one, two) = (f64::from(first[2]), f64::from(last[2]));
    let average = (light(1) * one + light(2) * two) / (one + two);
    let threshold = |by: f64| bar.set("theme.adaptiveThreshold", &(average + by).to_string());

    threshold(-10.0);
    bar.set("theme.adaptiveBy", "bar");
    see("all light", [OVER_LIGHT; 2]);
    bar.picture("whole");
    threshold(10.0);
    see("all dark", [OVER_DARK; 2]);

    // A flash behind it all changes nothing, and what stays does.
    page.paint(LIGHT, LIGHT);
    std::thread::sleep(Duration::from_millis(40));
    page.paint(LIGHT, DARK);
    never_all_light(&bar);
    std::thread::sleep(Duration::from_millis(1200));
    assert_eq!(themes(&bar.status()), [json!(OVER_DARK), json!(OVER_DARK)]);
    page.paint(LIGHT, LIGHT);
    see("light behind all", [OVER_LIGHT; 2]);

    // And back, at once.
    page.paint(LIGHT, DARK);
    bar.set("theme.adaptiveBy", "group");
    see("one of each again", [OVER_LIGHT, OVER_DARK]);
    assert!(bar.ask(&["quit"]).0);
    let log = bar.log();
    assert!(!log.contains("failed") && !log.contains("be seen"), "{log}");
}

/// Behind the bar is a window that draws nothing by itself, as most do, and the bar has to be done soon all the same.
#[test]
fn it_follows_soon() {
    follows(false);
}

/// Pictures of something that fills its monitor aren't taken all the time. The monitor is a stand-in, a strip of a real one.
#[test]
fn it_follows_what_fills_the_monitor() {
    follows(true);
}

fn follows(fills: bool) {
    let _alone = alone();
    let file = std::env::temp_dir().join(format!("quartz-strip-{}.json", std::process::id()));
    let mut more = vec![("QUARTZ_PRETEND", "pointer")];
    let mut strip = common::monitor().1;
    strip.top = strip.bottom - 150;
    if fills {
        let rect = [strip.left, strip.top, strip.right, strip.bottom];
        let screen = json!([{"name": "A", "rect": rect, "scale": 1.0, "primary": true}]);
        std::fs::write(&file, screen.to_string()).unwrap();
        more.push(("QUARTZ_SCREENS", file.to_str().unwrap()));
    }
    let bar = Running::start(9, &more);
    bar.until("the islands", |s| {
        s["islands"].as_array().is_some_and(|i| i.len() == 2) && !s["volume"]["percent"].is_null()
    });
    let status = bar.settled();
    let [first, last] = [0, 1].map(|at| numbers(&status["islands"][at]));
    let mut rect = RECT {
        left: first[0] - 60,
        top: first[1] - 40,
        right: last[0] + last[2] + 60,
        bottom: first[1] + first[3] + 8,
    };
    if fills {
        rect = strip;
    }
    let half = (rect.right - rect.left) / 2;
    MIDDLE.store(half as u32, SeqCst);
    let page = Page::open(rect, handle(&status["show"]));
    page.paint(LIGHT, LIGHT);
    bar.set("theme.adaptive", "true");
    let see = |what: &str, wanted: &str| {
        let start = Instant::now();
        bar.until(what, |s| {
            s["themes"][1] == wanted && s["themes"][2] == wanted
        });
        println!("{what}: {:?}", start.elapsed());
        start.elapsed()
    };
    see("at first", OVER_LIGHT);
    // Longer than it counts as restless.
    let calm = || std::thread::sleep(Duration::from_millis(3300));
    calm();
    page.paint(DARK, DARK);
    let drawn = see("drawn anew", OVER_DARK);
    page.show(false);
    page.paint(LIGHT, LIGHT);
    std::thread::sleep(Duration::from_millis(400));
    page.show(true);
    let came = see("another window", OVER_LIGHT);
    calm();
    page.paint(DARK, DARK);
    let again = see("drawn anew again", OVER_DARK);
    let most = if fills { 750 } else { 500 };
    for took in [drawn, came, again] {
        assert!(took < Duration::from_millis(most), "{took:?}");
    }
    assert!(!bar.log().contains("failed"), "{}", bar.log());
}

/// Text on clear glass is dark over something light and light over something dark, each part of it by what's behind that.
#[test]
fn text_reads_over_what_is_behind_it() {
    let _alone = alone();
    let bar = Running::start(9, &[("QUARTZ_PRETEND", "pointer")]);
    bar.until("the islands", |s| {
        s["islands"].as_array().is_some_and(|i| i.len() == 2) && !s["volume"]["percent"].is_null()
    });
    bar.set("theme.preset", "catppuccin-mocha");
    assert!(bar.ask(&["skin", "glass"]).0);
    let status = bar.settled();
    let [first, last] = [0, 1].map(|at| numbers(&status["islands"][at]));
    let rect = RECT {
        left: first[0] - 60,
        top: first[1] - 40,
        right: last[0] + last[2] + 60,
        bottom: first[1] + first[3] + 40,
    };
    let page = Page::open(rect, handle(&status["show"]));
    // The clock has nothing but text. In one picture, as each look at the screen itself waits for a frame.
    let items = status["items"].as_array().unwrap();
    let clock = items.iter().find(|item| item["item"] == "clock").unwrap();
    let island = numbers(&status["islands"][clock["island"].as_u64().unwrap() as usize]);
    let [start, width] = ["x", "width"].map(|key| clock[key].as_f64().unwrap() as i32);
    let (x, y, height) = (island[0] + start, island[1] + 6, island[3] - 12);
    for tint in ["0", "0.2", "0.5"] {
        bar.set("glass.tint", tint);
        for (grey, case) in [(LIGHT, "light"), (DARK, "dark")] {
            page.all(grey);
            std::thread::sleep(Duration::from_millis(900));
            let (darkest, lightest) = ends(x, y, width, height);
            println!("tint {tint} over {case}: {darkest} to {lightest}");
            // Half tinted over something light is a mid grey, which the palette's colours stand out less from than black.
            let least = if (tint, case) == ("0.5", "light") {
                50
            } else {
                90
            };
            assert!(lightest - darkest > least, "{tint} {case}");
            if case == "dark" {
                assert!(
                    lightest > 190 && darkest < 60,
                    "{tint}: {darkest}, {lightest}"
                );
            } else if tint != "0.5" {
                // The palette's own dark text, which isn't black.
                assert!(
                    darkest < 100 && lightest > 150,
                    "{tint}: {darkest}, {lightest}"
                );
            }
            bar.picture(&format!("{case}-{tint}"));
        }
    }
    assert!(!bar.log().contains("failed"), "{}", bar.log());
}

/// However clear the bar, what's behind the settings window shows no lighter than its texts can be read over.
#[test]
fn clear_glass_behind_the_window_is_held_back() {
    let _alone = alone();
    let bar = Running::start(9, &[("QUARTZ_PRETEND", "pointer")]);
    bar.until("the islands", |s| {
        s["islands"].as_array().is_some_and(|i| !i.is_empty())
    });
    bar.set("theme.preset", "catppuccin-mocha");
    bar.set("skin", "glass");
    bar.set("glass.tint", "0");
    assert!(bar.ask(&["settings"]).0);
    bar.until("held", |s| s["settings"]["cap"].is_u64());
    let window = bar.settings();
    let mut at = RECT::default();
    let how = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    unsafe {
        SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, how).unwrap();
        GetWindowRect(window, &mut at).unwrap();
    }
    let page = Page::open(at, window);
    // In the margin, where there's only the window's ground.
    let ground = |grey| {
        page.all(grey);
        std::thread::sleep(Duration::from_millis(900));
        unsafe {
            let screen = GetDC(None);
            let pixel = GetPixel(screen, at.left + 6, (at.top + at.bottom) / 2);
            ReleaseDC(None, screen);
            (pixel.0 >> 8) & 0xff
        }
    };
    let (light, dark) = (ground(LIGHT), ground(DARK));
    println!("{light} over light, {dark} over dark");
    // What's dark is all but left as it is.
    assert!(
        light < 150 && (DARK - 3..40).contains(&dark),
        "{light} over light, {dark} over dark"
    );
    page.all(LIGHT);
    bar.settings_picture("over-light");
    // Which leaves it under the page.
    unsafe { SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, how).unwrap() };
    // Every step of the tint does something, the same way all along.
    let mut before = u32::MAX;
    for tint in ["0", "0.3", "0.6", "1"] {
        bar.set("glass.tint", tint);
        // The window takes a moment to follow, sometimes more than a second.
        let since = Instant::now();
        let mut now = ground(LIGHT);
        while now + 5 >= before && since.elapsed() < Duration::from_secs(5) {
            now = ground(LIGHT);
        }
        assert!(now + 5 < before, "{tint}: {now} after {before}");
        before = now;
    }
    // A light palette is held from the other side.
    bar.set("glass.tint", "0");
    let dark = bar.status()["settings"]["cap"].clone();
    bar.set("theme.preset", "catppuccin-latte");
    bar.until("from below", |s| {
        s["settings"]["cap"].is_u64() && s["settings"]["cap"] != dark
    });
    std::thread::sleep(Duration::from_millis(500));
    page.all(DARK);
    bar.settings_picture("over-dark");
}

/// A window is pulled away from the bar and put back at once, with another one under it. Neither draws itself for that.
#[test]
fn it_keeps_up_with_a_window_pulled_away_and_back() {
    let _alone = alone();
    let bar = Running::start(9, &[("QUARTZ_PRETEND", "pointer")]);
    bar.until("the islands", |s| {
        s["islands"].as_array().is_some_and(|i| i.len() == 2) && !s["volume"]["percent"].is_null()
    });
    bar.set("glass.tint", "0");
    assert!(bar.ask(&["skin", "glass"]).0);
    let status = bar.settled();
    let [first, last] = [0, 1].map(|at| numbers(&status["islands"][at]));
    let rect = RECT {
        left: first[0] - 60,
        top: first[1] - 40,
        right: last[0] + last[2] + 60,
        bottom: first[1] + first[3] + 8,
    };
    let under = Page::open(rect, handle(&status["show"]));
    under.all(DARK);
    let over = Page::open(rect, handle(&status["show"]));
    over.all(LIGHT);
    // Inside the first island, left of its text.
    let spot = (first[0] + 9, first[1] + first[3] / 2);
    let grey = || unsafe {
        let screen = GetDC(None);
        let color = GetPixel(screen, spot.0, spot.1).0;
        ReleaseDC(None, screen);
        (color >> 8 & 0xff) as i32
    };
    for adaptive in ["false", "true"] {
        bar.set("theme.adaptive", adaptive);
        std::thread::sleep(Duration::from_millis(1500));
        let there = grey();
        for away in [20, 50, 100, 200, 400] {
            for step in 1..=5 {
                over.put((rect.left, rect.top - step * 40));
                std::thread::sleep(Duration::from_millis(8));
            }
            std::thread::sleep(Duration::from_millis(away));
            let gone = grey();
            for step in (0..5).rev() {
                over.put((rect.left, rect.top - step * 40));
                std::thread::sleep(Duration::from_millis(8));
            }
            let (start, mut wrong, mut seen) = (Instant::now(), Duration::ZERO, Vec::new());
            while start.elapsed() < Duration::from_millis(1200) {
                let now = grey();
                if (now - there).abs() > 6 {
                    wrong = start.elapsed();
                }
                if seen
                    .last()
                    .is_none_or(|(_, last): &(u128, i32)| (last - now).abs() > 6)
                {
                    seen.push((start.elapsed().as_millis(), now));
                }
                std::thread::sleep(Duration::from_millis(4));
            }
            // With other colours it also fades to them and back.
            let most = if adaptive == "true" { 450 } else { 110 };
            assert!(
                wrong < Duration::from_millis(most),
                "adaptive {adaptive}, {away} ms: {seen:?}"
            );
            println!(
                "adaptive {adaptive}, away {away} ms: {there}, gone {gone}, wrong for {wrong:?}: {seen:?}"
            );
        }
    }
}

/// Colours follow while a window is still being dragged, and at once when one comes back that was there before.
#[test]
fn colours_follow_a_window_that_moves_all_the_time() {
    let _alone = alone();
    let bar = Running::start(9, &[("QUARTZ_PRETEND", "pointer")]);
    bar.until("the islands", |s| {
        s["islands"].as_array().is_some_and(|i| i.len() == 2) && !s["volume"]["percent"].is_null()
    });
    let status = bar.settled();
    let [first, last] = [0, 1].map(|at| numbers(&status["islands"][at]));
    let bars = last[0] + last[2] - first[0];
    // Dark on its left and light on its right half, each wider than the bar.
    let rect = RECT {
        left: first[0] - 60,
        top: first[1] - 40,
        right: first[0] - 60 + 2 * (bars + 400),
        bottom: first[1] + first[3] + 8,
    };
    MIDDLE.store((bars + 400) as u32, SeqCst);
    let page = Page::open(rect, handle(&status["show"]));
    page.paint(DARK, LIGHT);
    bar.set("theme.adaptive", "true");
    let themes = |theme: &str| {
        let start = Instant::now();
        bar.until(theme, |s| {
            s["themes"][1] == theme && s["themes"][2] == theme
        });
        start.elapsed()
    };
    themes(OVER_DARK);
    std::thread::sleep(Duration::from_millis(600));
    // It never rests, but the light half is behind the bar all along.
    let moving = std::sync::atomic::AtomicBool::new(true);
    let took = std::thread::scope(|scope| {
        let (page, moving) = (page.window.0 as isize, &moving);
        scope.spawn(move || {
            for step in 0.. {
                if !moving.load(SeqCst) {
                    break;
                }
                let x = rect.left - bars - 440 - step % 40;
                let flags = SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSIZE;
                unsafe { SetWindowPos(HWND(page as *mut _), None, x, rect.top, 0, 0, flags) }
                    .unwrap();
                std::thread::sleep(Duration::from_millis(8));
            }
        });
        let took = themes(OVER_LIGHT);
        moving.store(false, SeqCst);
        took
    });
    page.put((rect.left, rect.top));
    let back = themes(OVER_DARK);
    println!("while it moves: {took:?}, back: {back:?}");
    for took in [took, back] {
        assert!(took < Duration::from_millis(250), "{took:?}");
    }
    assert!(!bar.log().contains("failed"), "{}", bar.log());
}

/// A page that changes quickly and then stays, and windows that are switched quickly. What's there at the end is what
/// counts, and nothing draws itself after that.
#[test]
fn it_follows_quick_switches() {
    let _alone = alone();
    let bar = Running::start(9, &[("QUARTZ_PRETEND", "pointer")]);
    bar.until("the islands", |s| {
        s["islands"].as_array().is_some_and(|i| i.len() == 2) && !s["volume"]["percent"].is_null()
    });
    let status = bar.settled();
    let [first, last] = [0, 1].map(|at| numbers(&status["islands"][at]));
    let rect = RECT {
        left: first[0] - 60,
        top: first[1] - 40,
        right: last[0] + last[2] + 60,
        bottom: first[1] + first[3] + 8,
    };
    let one = Page::open(rect, handle(&status["show"]));
    one.all(DARK);
    let two = Page::open(rect, handle(&status["show"]));
    two.all(LIGHT);
    bar.set("theme.adaptive", "true");
    let ends = |light: bool| {
        let wanted = if light { OVER_LIGHT } else { OVER_DARK };
        let start = Instant::now();
        let right = |s: &Value| s["themes"][1] == wanted && s["themes"][2] == wanted;
        let mut since = None;
        // It has to stay so, too.
        while start.elapsed() < Duration::from_secs(8) {
            match (right(&bar.status()), since) {
                (true, None) => since = Some(start.elapsed()),
                (false, _) => since = None,
                (true, Some(at)) if start.elapsed() > at + Duration::from_millis(600) => break,
                _ => {}
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        since.unwrap_or(Duration::from_secs(8))
    };
    ends(true);
    let mut all = Vec::new();
    for how in ["page", "order", "shown"] {
        for pause in [15, 130] {
            for times in [1, 4, 7] {
                let mut light = true;
                for time in 0..times {
                    if time > 0 {
                        std::thread::sleep(Duration::from_millis(pause));
                    }
                    light = !light;
                    match how {
                        "page" => two.all(if light { LIGHT } else { DARK }),
                        "order" => if light { &two } else { &one }.show(true),
                        _ => two.show(light),
                    }
                }
                let took = ends(light);
                println!("{how} every {pause} ms, {times} times: {took:?}");
                all.push((took, how, pause, times));
                match how {
                    "page" => two.all(LIGHT),
                    _ => two.show(true),
                }
                ends(true);
            }
        }
    }
    all.sort();
    let (most, ..) = all[all.len() - 1];
    assert!(
        most < Duration::from_millis(500),
        "{:?}",
        &all[all.len() - 12..]
    );
}

/// Groups change together, also over windows that Windows takes pictures of one by one. Windows switched quickly don't
/// pile up fades, which would hold up everything on the screen.
#[test]
fn groups_change_together_and_nothing_piles_up() {
    let _alone = alone();
    let bar = Running::start(9, &[("QUARTZ_PRETEND", "pointer")]);
    bar.until("the islands", |s| {
        s["islands"].as_array().is_some_and(|i| i.len() == 2) && !s["volume"]["percent"].is_null()
    });
    assert!(bar.ask(&["skin", "glass"]).0);
    let status = bar.settled();
    let [first, last] = [0, 1].map(|at| numbers(&status["islands"][at]));
    let middle = (first[0] + first[2] + last[0]) / 2;
    let all = RECT {
        left: first[0] - 60,
        top: first[1] - 40,
        right: last[0] + last[2] + 60,
        bottom: first[1] + first[3] + 8,
    };
    let below = handle(&status["show"]);
    let under = Page::open(all, below);
    under.all(DARK);
    let halves = [(all.left, middle), (middle, all.right)]
        .map(|(left, right)| Page::open(RECT { left, right, ..all }, below));
    // One a little after the other, or Windows hands over both pictures at once.
    let paint = |grey| {
        halves[0].all(grey);
        std::thread::sleep(Duration::from_millis(60));
        halves[1].all(grey);
    };
    paint(LIGHT);
    bar.set("theme.adaptive", "true");
    let change = |what: &str, wanted: &str| {
        let (start, apart) = (Instant::now(), Cell::new(0));
        bar.until(what, |s| {
            let [one, other] = [1, 2].map(|at| &s["themes"][at]);
            apart.set(apart.get() + u32::from(one != other));
            one == wanted && other == wanted
        });
        println!(
            "{what}: {:?}, seen apart {} times",
            start.elapsed(),
            apart.get()
        );
        assert!(start.elapsed() < Duration::from_millis(700), "{what}");
        assert_eq!(apart.get(), 0, "{what}");
    };
    bar.until("at first", |s| {
        s["themes"][1] == OVER_LIGHT && s["themes"][2] == OVER_LIGHT
    });
    for _ in 0..2 {
        // Longer than it counts as restless.
        std::thread::sleep(Duration::from_millis(3300));
        paint(DARK);
        change("drawn dark", OVER_DARK);
        std::thread::sleep(Duration::from_millis(3300));
        paint(LIGHT);
        change("drawn light", OVER_LIGHT);
        halves.iter().for_each(|half| half.show(false));
        change("gone", OVER_DARK);
        std::thread::sleep(Duration::from_millis(600));
        halves.iter().for_each(|half| half.show(true));
        change("back", OVER_LIGHT);
    }

    std::thread::sleep(Duration::from_millis(1000));
    let recording = bar.record("windows switched quickly");
    let (mut changes, mut last, mut most) = (0, Value::Null, 0);
    for turn in 0..40 {
        halves.iter().for_each(|half| half.show(turn % 2 == 1));
        std::thread::sleep(Duration::from_millis(120));
        let status = bar.status();
        changes += u32::from(status["themes"][1] != last);
        last = status["themes"][1].clone();
        // The first one or two fade.
        if turn > 5 {
            most = most.max(status["leaving"].as_u64().unwrap());
        }
    }
    recording.finish();
    println!("{changes} changes, at most {most} fading out");
    assert!(changes > 25 && most == 0, "{changes}, {most}");
    assert!(!bar.log().contains("failed"), "{}", bar.log());
}

/// The darkest and the lightest on this part of the screen.
fn ends(x: i32, y: i32, width: i32, height: i32) -> (i32, i32) {
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let picture = CreateCompatibleBitmap(screen, width, height);
        let before = SelectObject(memory, picture.into());
        BitBlt(memory, 0, 0, width, height, Some(screen), x, y, SRCCOPY).unwrap();
        SelectObject(memory, before);
        let mut about = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![[0u8; 4]; (width * height) as usize];
        let into = Some(pixels.as_mut_ptr().cast());
        let lines = height as u32;
        GetDIBits(memory, picture, 0, lines, into, &mut about, DIB_RGB_COLORS);
        let greys = pixels.iter().map(|pixel| i32::from(pixel[1]));
        let ends = greys.fold((255, 0), |ends, grey| (ends.0.min(grey), ends.1.max(grey)));
        _ = DeleteObject(picture.into());
        _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        ends
    }
}

/// A flyout's texts turn by what's behind them like the bar's, unless that's off.
#[test]
fn a_flyout_reads_over_what_is_behind_it() {
    let _alone = alone();
    let bar = Running::start(21, &[("QUARTZ_PRETEND", "pointer")]);
    bar.until("the islands", |s| {
        s["islands"].as_array().is_some_and(|i| i.len() == 2)
    });
    bar.set("theme.preset", "catppuccin-mocha");
    bar.set("glass.tint", "0");
    assert!(bar.ask(&["skin", "glass"]).0);
    bar.settled();
    let (x, _) = bar.middle(Some("cpu"));
    let left = numbers(&bar.status()["window"])[0];
    click_at(bar.input(), x - left, 20);
    bar.until("the flyout", |s| !s["flyout"].is_null());
    let status = bar.settled();
    let flyout = &status["flyout"];
    let [left, top, wide, tall] = numbers(&flyout["place"]);
    let rect = RECT {
        left: left - 40,
        top: top - 20,
        right: left + wide + 40,
        bottom: top + tall + 40,
    };
    let page = Page::open(rect, handle(&flyout["handle"]));
    // Its name, which is a text on nothing but the glass.
    let parts = flyout["parts"].as_array().unwrap();
    let title = parts.iter().find(|part| part["name"] == "Processor");
    let [x, y, width, height] = numbers(&title.unwrap_or_else(|| panic!("{parts:#?}"))["place"]);
    let seen = |case: &str, grey| {
        page.all(grey);
        std::thread::sleep(Duration::from_millis(900));
        let ends = ends(x, y, width, height);
        println!("{case}: {ends:?}");
        if let Some(folder) = std::env::var_os("TEST_PICTURES") {
            let name = format!("a_flyout_reads_over_what_is_behind_it--{case}.png");
            let shot = std::process::Command::new("pwsh")
                .args(["-NoProfile", "-File"])
                .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/shot.ps1"))
                .arg(std::path::PathBuf::from(folder).join(name))
                .args(["-X", &left.to_string(), "-Y", &top.to_string()])
                .args(["-Width", &wide.to_string(), "-Height", &tall.to_string()])
                .status();
            assert!(shot.unwrap().success());
        }
        ends
    };
    // The palette's dark text over something light, and its light one over something dark.
    let (darkest, _) = seen("light", LIGHT);
    assert!(darkest < 100, "over light: {darkest}");
    let (_, lightest) = seen("dark", DARK);
    assert!(lightest > 190, "over dark: {lightest}");
    bar.set("glass.adaptiveText", "false");
    bar.settled();
    let (darkest, _) = seen("off", LIGHT);
    assert!(darkest > 150, "turned off: {darkest}");
    assert!(!bar.log().contains("failed"), "{}", bar.log());
}
