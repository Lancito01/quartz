//! The real program from start to end, with a stand-in for GlazeWM. A bar shows at the bottom of the screen meanwhile.
//! The long test runs in parts, of which `TEST_PART` can name some: bar, settings, weather, edges, file.

mod common;
#[path = "../../platform/tests/server/mod.rs"]
mod server;
#[path = "../../platform/tests/server/web.rs"]
mod web;

use common::{
    Running, alone, click_at, handle, monitor, numbers, run_part, screens, settings_monitor,
};
use serde_json::{Value, json};
use server::{Client, event, monitors};
use std::{
    fs,
    net::TcpListener,
    process::Command,
    time::{Duration, Instant},
};
use web::Web;
use windows::Win32::{
    Foundation::*, Graphics::Gdi::*, UI::Controls::WM_MOUSELEAVE, UI::WindowsAndMessaging::*,
};

/// Clicks through the settings window as someone would, and sees what comes of it on the bar and in the file.
fn settings_window(bar: &Running) {
    let front = unsafe { GetForegroundWindow() };
    fs::write(bar.home.join("config.json"), r#"{"mine": 1}"#).unwrap();
    bar.until("the defaults", |s| {
        s["skin"] == "solid" && s["workspaces"]["style"] == "string"
    });
    // On the monitor the pointer is on, and the focus stays where it was. Whoever uses this PC may be going to another
    // monitor just then, so it's asked for again until the pointer stayed on one.
    bar.soon("the settings window by the pointer", || {
        let before = settings_monitor().0;
        assert!(bar.ask(&["settings"]).0);
        bar.until("the settings window", |s| {
            s["settings"]["page"] == "appearance"
        });
        let mut at = RECT::default();
        unsafe { GetWindowRect(bar.settings(), &mut at).unwrap() };
        let middle = POINT {
            x: (at.left + at.right) / 2,
            y: (at.top + at.bottom) / 2,
        };
        let (name, screen) = settings_monitor();
        name == before && unsafe { PtInRect(&screen, middle) }.as_bool()
    });
    let hwnd = bar.settings();
    assert_ne!(unsafe { GetForegroundWindow() }, hwnd);
    println!("in front before and after: {front:?} {:?}", unsafe {
        GetForegroundWindow()
    });
    // It's a window like any other: it could be clicked into.
    let style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
    assert_eq!(style & WS_EX_NOACTIVATE.0, 0);
    let point = |x: i32, y: i32| {
        LPARAM(((y as u32 as isize & 0xffff) << 16) | (x as u32 as isize & 0xffff))
    };
    let post = |message, wparam, lparam| unsafe {
        PostMessageW(Some(hwnd), message, WPARAM(wparam), lparam).unwrap()
    };
    let place = |name: &str| bar.place(name);
    let click = |name: &str| bar.click(name);
    let file = || {
        serde_json::from_str::<Value>(&fs::read_to_string(bar.home.join("config.json")).unwrap())
            .unwrap()
    };
    let saved = |path: &str, wanted: Value| {
        let start = Instant::now();
        while file().pointer(path) != Some(&wanted) {
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "{path} never became {wanted}: {}",
                file()
            );
            std::thread::sleep(Duration::from_millis(30));
        }
    };

    click("palette.family=nord");
    bar.until("nord", |s| s["theme"] == "nord");
    saved("/theme/preset", "nord".into());
    assert_eq!(file()["mine"], 1, "what isn't ours was lost");

    // Rows come with what they belong to.
    let has = |s: &Value, name: &str| s["settings"]["places"][name].is_array();
    click("skin=glass");
    bar.until("the tint", |s| s["skin"] == "glass" && has(s, "glass.tint"));

    // A drag is many changes and one step back.
    let [x, y, width, height] = place("glass.tint");
    let middle = y + height / 2;
    let recording = bar.record("dragging a slider");
    post(WM_LBUTTONDOWN, 1, point(x + width / 2, middle));
    for step in 0..=20 {
        post(
            WM_MOUSEMOVE,
            1,
            point(x + width / 2 + step * width / 20, middle),
        );
    }
    post(WM_LBUTTONUP, 0, point(x + width, middle));
    saved("/glass/tint", 1.0.into());
    recording.finish();

    click("page sections");
    bar.until("sections", |s| {
        s["settings"]["page"] == "sections" && s["settings"]["scroll"] == 0.0
    });
    let picked = |item: &str| bar.until(item, |s| s["settings"]["picked"] == item);
    click("arrangement=clock");
    picked("clock");
    let clock = bar.status()["clock"]["text"].as_str().unwrap().len();
    click("clock.fullDate=false");
    bar.until("the time alone", |s| {
        s["clock"]["text"].as_str().unwrap().len() < clock
    });
    click("arrangement=workspaces");
    picked("workspaces");
    click("workspaces.style=keys");
    bar.until("keys", |s| s["workspaces"]["style"] == "keys");

    let undo = || {
        let steps = |s: &Value| s["undo"].as_i64().unwrap();
        let before = steps(&bar.status());
        click("Undo the last change");
        bar.until("a step back", |s| steps(s) == before - 1);
    };

    // Dragged to the other end, and only then is it news.
    let items = |s: &Value| {
        s["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["item"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let before = items(&bar.status());
    let [x, y, width, height] = place("arrangement=clock");
    let (start, middle) = (x + width / 2, y + height / 2);
    post(WM_LBUTTONDOWN, 1, point(start, middle));
    for step in 1..=20 {
        post(WM_MOUSEMOVE, 1, point(start + step * 22, middle));
    }
    assert_eq!(items(&bar.status()), before);
    post(WM_LBUTTONUP, 0, point(start + 440, middle));
    bar.until("the clock at the end", |s| {
        items(s).last().unwrap() == "clock"
    });
    picked("workspaces");

    // Sections come and go.
    click("arrangement=memory");
    picked("memory");
    let middle_of = |name: &str| {
        let [x, y, width, height] = place(name);
        (x + width / 2, y + height / 2)
    };
    let (from, to) = (
        middle_of("arrangement=memory"),
        middle_of("hidden.sections"),
    );
    post(WM_LBUTTONDOWN, 1, point(from.0, from.1));
    for step in 1..=20 {
        let at = |from: i32, to: i32| from + (to - from) * step / 20;
        post(WM_MOUSEMOVE, 1, point(at(from.0, to.0), at(from.1, to.1)));
    }
    post(WM_LBUTTONUP, 0, point(to.0, to.1));
    bar.until("no memory", |s| {
        !items(s).contains(&"memory".to_owned()) && has(s, "hidden.sections=memory")
    });
    // Or the window would write over it.
    saved("/sections/memory", false.into());
    bar.set("sections.memory", "true");
    let status = bar.until("memory", |s| {
        items(s).contains(&"memory".to_owned()) && s["memory"]["percent"].as_i64().unwrap() > 0
    });
    // The clock is in a group of its own, at the right side, which had none.
    assert_eq!(status["islands"].as_array().unwrap().len(), 4);

    // Faster than anyone can. Where the tabs are depends on the page before.
    let mut tabs = Vec::new();
    for page in ["layout", "config", "appearance", "sections"] {
        let [x, y, width, height] = place(&format!("page {page}"));
        tabs.push(point(x + width / 2, y + height / 2));
        click(&format!("page {page}"));
        bar.until(page, |s| s["settings"]["page"] == page);
    }
    // Something that's only on the last page, clicked after all that, shows when all of it has been taken in.
    let [x, y, width, height] = place("arrangement=cpu");
    let last = point(x + width / 2, y + height / 2);
    let recording = bar.record("switching pages faster than anyone can");
    for at in tabs.repeat(3) {
        post(WM_LBUTTONDOWN, 1, at);
        post(WM_LBUTTONUP, 0, at);
    }
    post(WM_LBUTTONDOWN, 1, last);
    post(WM_LBUTTONUP, 0, last);
    bar.until("the last page, and a click on it", |s| {
        s["settings"]["page"] == "sections" && s["settings"]["picked"] == "cpu"
    });
    // Its own time on the processor, which others' work doesn't add to. Around 20 ms in a debug build.
    let each = recording.finish() / 12.0;
    assert!(each < 100.0, "a switch costs {each:.0} ms of processor");
    click("page config");
    // How many steps that is depends on how fast the changes came after each other.
    for _ in 0..3 {
        if items(&bar.status()) != before {
            undo();
            // The bar is built again a moment after the step, and it's saved after that.
            bar.until("it saved", |s| s["saved"] == true);
        }
    }
    bar.until("the clock back", |s| items(s) == before);
    click("page sections");
    bar.until("sections again", |s| s["settings"]["page"] == "sections");
    click("arrangement=clock");
    picked("clock");

    // Pressed here and let go there is no click.
    let [from, to] = ["clock.fullDate=false", "clock.showSeconds"].map(place);
    post(WM_LBUTTONDOWN, 1, point(from[0] + 5, from[1] + 5));
    post(WM_LBUTTONUP, 0, point(to[0] + 5, to[1] + 5));

    click("page config");
    bar.until("config", |s| s["settings"]["page"] == "config");
    for (name, look) in [("the style", "string"), ("nothing more", "string")] {
        undo();
        bar.until(name, |s| s["workspaces"]["style"] == look);
    }
    // The second one brought the date back, and the next takes back the whole drag.
    bar.until("the date", |s| {
        s["clock"]["text"].as_str().unwrap().len() == clock
    });
    undo();
    // Before the file is looked at, and written from here, which the window would otherwise write over.
    bar.until("it saved", |s| s["saved"] == true);
    assert_ne!(file().pointer("/glass/tint"), Some(&1.0.into()));
    assert_eq!(bar.status()["skin"], "glass");
    click("Start over");
    bar.until("the defaults", |s| {
        s["theme"] == "tau" && s["skin"] == "solid"
    });
    click("Undo the last change");
    bar.until("everything back", |s| {
        s["theme"] == "nord" && s["skin"] == "glass"
    });

    // Keys: the first tab stop is the page, then its rows.
    let key = |key: u16| post(WM_KEYDOWN, key as usize, LPARAM(0));
    const TAB: u16 = 9;
    const RIGHT: u16 = 39;
    const ESCAPE: u16 = 27;
    key(TAB);
    key(RIGHT);
    bar.until("the first page again", |s| {
        s["settings"]["page"] == "appearance"
    });
    // The three of the glass are before the palettes.
    (0..4).for_each(|_| key(TAB));
    key(RIGHT);
    let theme = bar.until("another theme", |s| s["theme"] != "nord")["theme"].clone();
    saved("/theme/preset", theme);

    // A mistake in the file is shown, and edits from outside too.
    fs::write(bar.home.join("config.json"), "{ broken").unwrap();
    bar.until("the problem", |s| {
        s["settings"]["problem"]
            .as_str()
            .is_some_and(|p| p.contains("JSON"))
    });
    fs::write(bar.home.join("config.json"), "{}").unwrap();
    bar.until("no problem", |s| s["settings"]["problem"].is_null());

    key(ESCAPE);
    bar.until("it closed", |s| s["settings"].is_null());
    assert!(!unsafe { IsWindow(Some(hwnd)) }.as_bool());
    assert!(bar.ask(&["settings"]).0);
    bar.until("it opened", |s| !s["settings"].is_null());
    unsafe { PostMessageW(Some(bar.settings()), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap() };
    bar.until("it closed", |s| s["settings"].is_null());
}

#[test]
fn starts_reacts_switches_and_stops() {
    let _alone = alone();
    let web = Web::start();
    let port = web.port.to_string();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut bar = Running::start(
        listener.local_addr().unwrap().port(),
        &[
            ("QUARTZ_PRETEND", "pointer"),
            ("QUARTZ_WEATHER_PORT", &port),
            // How many islands there are goes by it, so not by what the owner plays.
            (
                "QUARTZ_PLAYING",
                r#"{"app": "", "title": "A song", "position": 60, "end": 200}"#,
            ),
        ],
    );
    let mut glaze = Client::accept(&listener);
    glaze.greet();
    let monitor = bar.status()["monitor"].as_str().unwrap().to_owned();
    glaze.send(&monitors(&monitor, &["1", "2", "web"], "2"));
    bar.until("the workspaces", |s| {
        s["tabs"].as_array().unwrap().len() == 3 && s["islands"].as_array().unwrap().len() == 3
    });

    if run_part("bar") {
        clicks_and_looks(&bar, &mut glaze, &monitor);
    }
    if run_part("settings") {
        settings_window(&bar);
    }
    if run_part("weather") {
        weather(&bar, &web);
    }
    if run_part("edges") {
        // Moves with its settings.
        let bottom = numbers(&bar.status()["window"]);
        bar.set("bar.direction", "top");
        bar.until("the top", |s| numbers(&s["window"])[1] < bottom[1]);
        bar.set("bar.direction", "bottom");
        bar.until("the bottom", |s| numbers(&s["window"]) == bottom);
        shapes(&bar);
    }
    if run_part("file") {
        // Mistakes are refused by the command, and ignored in the file.
        assert!(!bar.ask(&["theme", "nope"]).0);
        assert!(!bar.ask(&["nonsense"]).0);
        fs::write(
            bar.home.join("config.json"),
            r#"{"theme":{"preset":"nord","radius":-4},"skin":7}"#,
        )
        .unwrap();
        bar.until("the valid part", |s| {
            s["theme"] == "nord" && s["skin"] == "solid"
        });
        fs::write(bar.home.join("config.json"), "{ broken").unwrap();
        bar.until("the defaults", |s| s["theme"] == "tau");
        assert!(bar.log().contains("ignored theme.radius"));
    }

    // Goes on without GlazeWM. That it connects again is a test of the client in platform.
    drop(glaze);
    bar.until("no workspaces", |s| {
        s["glazewm"] == false && s["islands"].as_array().unwrap().len() == 2
    });

    // A second one with the same settings doesn't stay.
    let mut second = Command::new(env!("CARGO_BIN_EXE_quartz"))
        .env("QUARTZ_HOME", &bar.home)
        .spawn()
        .unwrap();
    let start = Instant::now();
    let left = loop {
        if let Some(left) = second.try_wait().unwrap() {
            break left;
        }
        if start.elapsed() > Duration::from_secs(5) {
            _ = second.kill();
            panic!("the second one stayed");
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    assert!(left.success());
    // It's how to get back to a bar that lets every click through.
    bar.until("its settings", |s| !s["settings"].is_null());

    assert_eq!(bar.ask(&["quit"]).1.trim(), "stopped");
    assert!(bar.process.wait().unwrap().success());
    let log = bar.log();
    assert!(!log.contains("failed") && !log.contains("crashed"), "{log}");
    assert!(!bar.ask(&["status"]).0);
}

/// What takes the pointer, what a click and the wheel do, and how it can look.
fn clicks_and_looks(bar: &Running, glaze: &mut Client, monitor: &str) {
    let status = bar.settled();

    // Takes the pointer on the islands, and nowhere else.
    let input = bar.input();
    let (first, second) = (
        numbers(&status["islands"][0]),
        numbers(&status["islands"][1]),
    );
    let at = |x, y| unsafe { WindowFromPoint(POINT { x, y }) };
    let middle = first[1] + first[3] / 2;
    assert_eq!(at(first[0] + first[2] / 2, middle), input);
    assert_eq!(at(second[0] + second[2] / 2, middle), input);
    assert_ne!(
        at((first[0] + first[2] + second[0]) / 2, middle),
        input,
        "the gap takes clicks"
    );
    assert_ne!(at(first[0] - 3, middle), input);
    assert_ne!(
        at(first[0] + first[2] / 2, first[1] - 3),
        input,
        "the shadow takes clicks"
    );

    // Clicks and the wheel go to GlazeWM.
    let window = numbers(&status["window"]);
    let send = |message, wparam: usize, x: i32| unsafe {
        PostMessageW(
            Some(input),
            message,
            WPARAM(wparam),
            LPARAM((x - window[0]) as isize & 0xffff),
        )
        .unwrap();
    };
    send(WM_LBUTTONDOWN, 1, first[0] + 18);
    send(WM_LBUTTONUP, 0, first[0] + 18);
    assert_eq!(glaze.next(), "command focus --workspace 1");
    // The last one is right before the map of the windows.
    let last = status["beside"]["layout"][0].as_f64().unwrap() as i32 - 10;
    send(WM_LBUTTONDOWN, 1, last);
    send(WM_LBUTTONUP, 0, last);
    assert_eq!(glaze.next(), "command focus --workspace web");
    send(WM_MOUSEMOVE, 0, first[0] + 18);
    send(
        WM_MOUSEWHEEL,
        (-120i32 as u16 as usize) << 16,
        first[0] + 18,
    );
    assert_eq!(glaze.next(), "command focus --workspace web");
    // Two halves of a step are one.
    send(WM_MOUSEMOVE, 0, first[0] + 18);
    send(WM_MOUSEWHEEL, 60 << 16, first[0] + 18);
    send(WM_MOUSEMOVE, 0, first[0] + 18);
    send(WM_MOUSEWHEEL, 60 << 16, first[0] + 18);
    assert_eq!(glaze.next(), "command focus --workspace 1");

    // Every backdrop, and workspaces that come and go. Each style with each of these is a test of its own in view.rs.
    assert!(bar.ask(&["backdrop", "live"]).0);
    let glass = |backdrop: &str| {
        bar.until(backdrop, |s| {
            s["skin"] == "glass" && s["backdrop"] == backdrop
        });
    };
    glass("live");
    for backdrop in ["wallpaper", "live"] {
        bar.set("glass.backdrop", backdrop);
        glass(backdrop);
    }
    glaze.send(&event());
    assert_eq!(glaze.next(), "query monitors");
    glaze.send(&monitors(monitor, &["1", "3"], "3"));
    bar.until("other workspaces", |s| {
        s["tabs"].as_array().unwrap().len() == 2
    });
    for (command, value) in [("theme", "tau"), ("skin", "solid")] {
        assert!(bar.ask(&[command, value]).0);
        bar.until(value, |s| s[command] == value);
    }
}

/// The bars of a status, by monitor.
/// Attached to the edge and spread out, it reaches the sides of the screen, and a background takes clicks between.
fn shapes(bar: &Running) {
    let (_, screen) = monitor();
    let shape = |more: &str| {
        let text = format!(
            r#"{{"bar":{{"attached":true,"groupPlacement":"spread","outerMarginLeft":30{more}}}}}"#
        );
        fs::write(bar.home.join("config.json"), text).unwrap();
    };
    shape("");
    let status = bar.until("three at the edge", |s| {
        let islands = s["islands"].as_array().unwrap();
        islands.len() == 3 && numbers(&islands[2])[1] + numbers(&islands[2])[3] == screen.bottom
    });
    let [first, second, last] = [0, 1, 2].map(|number| numbers(&status["islands"][number]));
    assert_eq!(first[0], screen.left + 30);
    assert_eq!(last[0] + last[2], screen.right);
    let window = numbers(&status["window"]);
    assert_eq!(window[1] + window[3], screen.bottom);
    let at = |x, y| unsafe { WindowFromPoint(POINT { x, y }) };
    let between = (first[0] + first[2] + second[0]) / 2;
    assert_eq!(at(last[0] + last[2] - 1, screen.bottom - 1), bar.input());
    assert_ne!(at(between, screen.bottom - 20), bar.input());
    // Asked of Windows only in the test below, as it moves the windows of whoever uses the PC.
    assert_eq!(status["reserved"], json!([]));
    shape(r#","gradient":"top","height":44,"reserveSpace":true"#);
    let status = bar.until("a background", |s| !s["bars"][0]["background"].is_null());
    assert_eq!(status["reserved"], json!([44]));
    assert_eq!(at(between, screen.bottom - 20), bar.input());
    // From end to end, over the space at the side too.
    assert_eq!(at(screen.left + 10, screen.bottom - 20), bar.input());
}

/// Windows of others move for a few seconds, so it only runs when asked for:
/// `cargo test -p quartz --test whole -- --ignored --nocapture`
#[test]
#[ignore = "changes the working area of the screen"]
fn windows_end_where_the_bar_begins() {
    let _alone = alone();
    let (_, screen) = monitor();
    let work = || unsafe {
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let monitor = MonitorFromRect(&screen, MONITOR_DEFAULTTONEAREST);
        assert!(GetMonitorInfoW(monitor, &mut info).as_bool());
        info.rcWork
    };
    let before = work();
    let start = || Running::start(1, &[("QUARTZ_PRETEND", "sound")]);
    let set = |bar: &Running, path: &str, value: &str| assert!(bar.ask(&["set", path, value]).0);
    let ends = |bar: &Running, bottom: i32| {
        bar.soon(&format!("windows end at {bottom}"), || {
            work().bottom == bottom
        });
        let now = work();
        assert_eq!(
            (now.left, now.top, now.right),
            (before.left, before.top, before.right)
        );
    };
    let bar = start();
    bar.until("the bar", |s| s["reserved"] == json!([]));
    set(&bar, "bar.reserveSpace", "true");
    ends(&bar, before.bottom - 48);
    set(&bar, "bar.height", "50");
    ends(&bar, before.bottom - 58);
    assert!(bar.ask(&["hide"]).0);
    ends(&bar, before.bottom);
    assert!(bar.ask(&["show"]).0);
    ends(&bar, before.bottom - 58);
    set(&bar, "bar.direction", "top");
    bar.soon("it at the top", || {
        work().top == before.top + 58 && work().bottom == before.bottom
    });
    set(&bar, "bar.direction", "bottom");
    ends(&bar, before.bottom - 58);
    assert!(bar.ask(&["quit"]).0);
    assert_eq!(work(), before, "it kept some after quitting");

    // Killed, as it would be by a crash.
    let mut bar = start();
    ends(&bar, before.bottom - 58);
    bar.process.kill().unwrap();
    bar.process.wait().unwrap();
    ends(&bar, before.bottom);
}

fn bars(status: &Value) -> Vec<(String, Value)> {
    let bars = status["bars"].as_array().unwrap().iter();
    bars.map(|bar| (bar["monitor"].as_str().unwrap().to_owned(), bar.clone()))
        .collect()
}

fn has(bar: &Value, item: &str) -> bool {
    let items = bar["items"].as_array().unwrap();
    items.iter().any(|i| i["item"] == item)
}

/// Monitors that come, go, swap and change their scaling. All of them are parts of the one for tests.
#[test]
fn follows_the_monitors() {
    let _alone = alone();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let (_, all) = monitor();
    let half = (all.left + all.right) / 2;
    let list = std::env::temp_dir().join(format!("quartz-screens-{}.json", std::process::id()));
    let left = [all.left, all.top, half, all.bottom];
    let right = [half, all.top, all.right, all.bottom];
    let screen = |name: &str, rect: [i32; 4], scale: f32, primary: bool| json!({"name": name, "rect": rect, "scale": scale, "primary": primary});
    let set = |screens: Vec<Value>| fs::write(&list, json!(screens).to_string()).unwrap();
    set(vec![
        screen("B", right, 1.0, false),
        screen("A", left, 1.0, true),
    ]);
    let bar = Running::start(
        listener.local_addr().unwrap().port(),
        &[
            ("QUARTZ_PRETEND", "pointer"),
            ("QUARTZ_MONITOR", ""),
            ("QUARTZ_SCREENS", list.to_str().unwrap()),
        ],
    );
    let mut glaze = Client::accept(&listener);
    glaze.greet();
    glaze.send(&server::on_monitors(&[
        ("A", &["1", "2"], "1"),
        ("B", &["8", "9", "web"], "9"),
    ]));
    let changed = || unsafe {
        PostMessageW(Some(bar.main()), WM_DISPLAYCHANGE, WPARAM(0), LPARAM(0)).unwrap();
    };
    let names = |s: &Value| {
        bars(s)
            .into_iter()
            .map(|(name, _)| name)
            .collect::<Vec<_>>()
    };

    // Each has its own workspaces, and the main one what's only for it.
    let status = bar.until("both bars with their workspaces", |s| {
        let shown: Vec<_> = bars(s)
            .iter()
            .map(|(name, bar)| (name.clone(), bar["tabs"].as_array().unwrap().len()))
            .collect();
        shown == [("A".to_owned(), 2), ("B".to_owned(), 3)] && has(&s["bars"][0], "volume")
    });
    let [main, other] = [&status["bars"][0], &status["bars"][1]];
    assert_eq!(
        (&main["main"], &other["main"]),
        (&json!(true), &json!(false))
    );
    for item in ["volume", "network", "media"] {
        assert!(!has(other, item), "{item} is only for the main one");
    }
    assert!(has(other, "clock") && has(other, "cpu"));
    let inside = |bar: &Value, screen: [i32; 4]| {
        // The window has room for the shadow, which can reach over the edge.
        bar["islands"].as_array().unwrap().iter().all(|island| {
            let [x, y, width, height] = numbers(island);
            x >= screen[0] && x + width <= screen[2] && y >= screen[1] && y + height <= screen[3]
        })
    };
    assert!(
        inside(main, left) && inside(other, right),
        "{main:#} {other:#}"
    );
    bar.set("bar.primaryMonitorOnly", r#"["clock"]"#);
    bar.until("the volume on both", |s| {
        has(&s["bars"][1], "volume") && !has(&s["bars"][1], "clock")
    });
    bar.set("bar.primaryMonitorOnly", r#"["media"]"#);
    bar.until("the clock on both", |s| has(&s["bars"][1], "clock"));

    // A click goes to the bar it's on, and only one of them has the pointer.
    let status = bar.status();
    let bar_at = |index: usize| {
        let bar = &status["bars"][index];
        let input = handle(&bar["input"]);
        let [island, ..] = numbers(&bar["islands"][0]);
        (input, island - numbers(&bar["window"])[0])
    };
    let send = |window: HWND, message, x: i32| unsafe {
        PostMessageW(Some(window), message, WPARAM(0), LPARAM(x as isize)).unwrap()
    };
    let (second, _) = bar_at(1);
    // The last one is right before the map of the windows.
    let map = status["bars"][1]["beside"]["layout"][0].as_f64().unwrap() as i32;
    let last = map - 10 - numbers(&status["bars"][1]["window"])[0];
    for message in [WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP] {
        send(second, message, last);
    }
    assert_eq!(glaze.next(), "command focus --workspace web");
    bar.set("bar.hoverFade", "always");
    let faded = |s: &Value| [0, 1].map(|bar| s["bars"][bar]["faded"].is_number());
    bar.until("the second faded", |s| faded(s) == [false, true]);
    // The first hears of the pointer before the second hears that it's gone.
    let (first, x) = bar_at(0);
    send(first, WM_MOUSEMOVE, x + 18);
    bar.until("the first faded", |s| faded(s) == [true, false]);
    send(second, WM_MOUSELEAVE, 0);
    assert_eq!(faded(&bar.status()), [true, false]);
    send(first, WM_MOUSELEAVE, 0);
    bar.until("none faded", |s| faded(s) == [false, false]);
    bar.set("bar.clickThrough", "true");
    // It says nothing about it.
    let status = bar.until("clicks going through", |s| s["clickThrough"] == true);
    assert!(status["tip"].is_null(), "{status:#}");
    bar.set("bar.clickThrough", "false");

    // One gets other scaling. The other's window stays, and so does its own.
    let recording = bar.record("monitors changing");
    let before = [0, 1].map(|bar| status["bars"][bar]["input"].clone());
    set(vec![
        screen("A", left, 1.0, true),
        screen("B", right, 1.5, false),
    ]);
    changed();
    let status = bar.until("a larger bar", |s| {
        let height = |bar: usize| numbers(&s["bars"][bar]["window"])[3] as f32;
        s["bars"][1]["scale"] == 1.5 && (height(1) / height(0) - 1.5).abs() < 0.05
    });
    assert_eq!(
        [0, 1].map(|bar| status["bars"][bar]["input"].clone()),
        before
    );
    let [_, y, _, height] = numbers(&status["bars"][1]["islands"][0]);
    assert!((all.top..all.bottom).contains(&y) && y + height <= all.bottom);

    // They swap places, and another one is the main one.
    set(vec![
        screen("A", right, 1.0, false),
        screen("B", left, 1.0, true),
    ]);
    changed();
    let status = bar.until("them swapped", |s| {
        names(s) == ["B", "A"] && s["bars"][0]["scale"] == 1.0
    });
    assert!(inside(&status["bars"][0], left) && inside(&status["bars"][1], right));
    assert_eq!(status["bars"][0]["main"], true);
    assert_eq!(status["bars"][0]["tabs"].as_array().unwrap().len(), 3);

    // One goes, then all, as they do while the PC sleeps, and then they're back.
    set(vec![screen("A", left, 1.0, true)]);
    changed();
    let status = bar.until("one bar", |s| names(s) == ["A"]);
    assert_eq!(status["bars"][0]["main"], true);
    assert!(
        !unsafe { IsWindow(Some(second)) }.as_bool() || !unsafe { IsWindow(Some(first)) }.as_bool()
    );
    set(vec![]);
    changed();
    bar.until("no bar", |s| s["bars"] == json!([]));
    bar.set("bar.clickThrough", "true");
    bar.set("bar.clickThrough", "false");
    assert!(bar.ask(&["hide"]).0);
    set(vec![
        screen("A", left, 1.0, true),
        screen("B", right, 1.0, false),
    ]);
    changed();
    let status = bar.until("both bars, still hidden", |s| names(s) == ["A", "B"]);
    let visible =
        |bar: &Value, window: &str| unsafe { IsWindowVisible(handle(&bar[window])) }.as_bool();
    assert!(!visible(&status["bars"][1], "show") && !visible(&status["bars"][1], "input"));
    assert!(bar.ask(&["show"]).0);
    bar.soon("both windows", || {
        visible(&status["bars"][1], "show") && visible(&status["bars"][1], "input")
    });
    recording.finish();

    // By its name, only that one has a bar. One that isn't there falls back to the main one.
    for (setting, wanted) in [
        ("B", &["B"][..]),
        ("primary", &["A"]),
        ("gone", &["A"]),
        ("all", &["A", "B"]),
    ] {
        bar.set("bar.monitor", setting);
        bar.until(setting, |s| names(s) == wanted);
    }
    // Someone closing one of the windows ends the program properly.
    let input = handle(&bar.status()["bars"][1]["input"]);
    unsafe { PostMessageW(Some(input), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap() };
    let start = Instant::now();
    while bar.ask(&["status"]).0 {
        assert!(start.elapsed() < Duration::from_secs(5), "it's still there");
        std::thread::sleep(Duration::from_millis(50));
    }
    let log = bar.log();
    assert!(!log.contains("failed") && !log.contains("crashed"), "{log}");
    _ = fs::remove_file(&list);
}

/// Someone types a place, and the weather there comes to the bar. Before that, nothing is asked.
fn weather(bar: &Running, web: &Web) {
    web.answer("/v1/search", 200, web::OSLO);
    web.answer("/v1/forecast", 200, &web::weather(-3.6, 71, false));
    assert!(bar.ask(&["settings"]).0);
    bar.until("it opened", |s| !s["settings"].is_null());
    let status = bar.status();
    assert!(!has(&status["bars"][0], "weather") && !has(&status["bars"][0], "keyboard"));
    bar.click("page sections");
    bar.until("sections", |s| s["settings"]["page"] == "sections");
    bar.click("arrangement=weather");
    bar.until("the weather's settings", |s| {
        s["settings"]["picked"] == "weather"
    });
    let panel = bar.settings();
    let send = |message, what: usize| unsafe {
        PostMessageW(Some(panel), message, WPARAM(what), LPARAM(0)).unwrap()
    };
    let write = |text: &str| {
        for letter in text.encode_utf16() {
            send(WM_CHAR, letter.into());
        }
    };
    let line = |s: &Value| s["settings"]["keys"]["weather.place"].clone();
    const ENTER: usize = 13;
    const ESCAPE: usize = 27;
    const BACK: usize = 8;

    // Letters without a line to type in go nowhere, and Escape there only leaves the line.
    write("x");
    bar.click("weather.place=record");
    write("Bergen");
    bar.until("it typed", |s| {
        line(s)["text"] == "Bergen" && line(s)["caret"] == 6
    });
    send(WM_KEYDOWN, ESCAPE);
    let status = bar.until("nothing typed", |s| line(s)["caret"].is_null());
    assert_eq!(line(&status)["text"], "City or coordinates");
    assert!(web.asked().is_empty(), "it asked before a place was set");

    bar.click("weather.place=record");
    write("oslx");
    send(WM_KEYDOWN, BACK);
    write("o");
    send(WM_KEYDOWN, ENTER);
    let status = bar.until("the weather", |s| s["weather"]["now"] == "-4°C");
    assert_eq!(line(&status)["text"], "oslo");
    assert_eq!(line(&status)["line"], "Oslo, Norway");
    assert!(has(&status["bars"][0], "weather"));
    assert_eq!(web.asked().len(), 2);

    // The middle button changes the unit without asking again, and so does hiding it for a moment. The left one doesn't.
    let window = numbers(&status["window"]);
    let point = |what: &str| {
        let (x, y) = bar.middle(Some(what));
        (x - window[0], y - window[1])
    };
    let (x, y) = point("weather");
    click_at(bar.input(), x, y);
    let middle = LPARAM((y as isize) << 16 | x as isize);
    unsafe { PostMessageW(Some(bar.input()), WM_MBUTTONDOWN, WPARAM(0), middle).unwrap() };
    // Had both changed it, it would be what it was.
    bar.until("Fahrenheit", |s| s["weather"]["now"] == "26°F");
    unsafe {
        PostMessageW(
            Some(bar.input()),
            WM_MOUSEMOVE,
            WPARAM(0),
            LPARAM(x as isize),
        )
        .unwrap()
    };
    unsafe { PostMessageW(Some(bar.input()), WM_MOUSELEAVE, WPARAM(0), LPARAM(0)).unwrap() };
    for how in ["hide", "show"] {
        assert!(bar.ask(&[how]).0);
    }
    bar.until("it saved", |s| s["saved"] == true);
    for (show, there) in [("false", false), ("auto", true)] {
        bar.set("sections.weather", show);
        bar.until(show, |s| has(&s["bars"][0], "weather") == there);
    }
    // The left click opened the flyout, which asks for the days ahead: once, though the answer has none.
    assert_eq!(web.asked().len(), 3);

    // A click elsewhere takes over what was typed. A place that isn't one says so.
    web.answer("/v1/search", 200, "{}");
    bar.click("weather.place=record");
    write(" xyz");
    bar.click("arrangement=weather");
    let status = bar.until("no such place", |s| s["weather"]["problem"].is_string());
    assert!(status["weather"]["now"].is_null() && !has(&status["bars"][0], "weather"));
    assert_eq!(line(&status)["line"], "No place has that name");
    // Taken away, and found by the address only once that's allowed.
    bar.click("weather.place=clear");
    bar.until("no place", |s| line(s)["text"] == "City or coordinates");
    let asked = web.paths();
    assert!(
        !asked.iter().any(|path| path.contains("/ip/")) && asked.len() == 4,
        "{asked:?}"
    );
    let geo =
        r#"{"latitude":"47.3769","longitude":"8.5417","city":"Zurich","country":"Switzerland"}"#;
    web.answer("/v1/ip/geo.json", 200, geo);
    bar.click("weather.findByIp");
    bar.until("the weather here", |s| {
        s["weather"]["place"] == "Zurich, Switzerland" && s["weather"]["now"] == "26°F"
    });
    bar.click("weather.findByIp");
    bar.until("none", |s| {
        s["weather"]["now"].is_null() && !has(&s["bars"][0], "weather")
    });
    // What's changed in the window counts until it's in the file.
    bar.until("it saved", |s| s["saved"] == true);

    bar.set("sections.keyboard", "true");
    let status = bar.until("the layout", |s| has(&s["bars"][0], "keyboard"));
    assert!(status["keyboard"]["layout"].as_str().unwrap().len() >= 2);
    fs::write(bar.home.join("config.json"), "{}").unwrap();
    bar.until("the defaults", |s| {
        s["keyboard"]["layout"] != "" && !has(&s["bars"][0], "keyboard")
    });
    unsafe { PostMessageW(Some(panel), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap() };
    bar.until("it closed", |s| s["settings"].is_null());
}

/// The one test that shows something on the other monitors, for a moment.
#[test]
fn every_monitor_has_a_bar() {
    let _alone = alone();
    let bar = Running::start(1, &[("QUARTZ_PRETEND", "pointer"), ("QUARTZ_MONITOR", "")]);
    let real = screens();
    let status = bar.until("all bars", |s| bars(s).len() == real.len());
    for (screen, (name, bar)) in real.iter().zip(bars(&status)) {
        assert_eq!((&screen.name, screen.primary), (&name, bar["main"] == true));
        let [x, y, width, height] = numbers(&bar["window"]);
        let middle = (x + width / 2, y + height / 2);
        let rect = screen.rect;
        assert!(
            (rect.left..rect.right).contains(&middle.0)
                && (rect.top..rect.bottom).contains(&middle.1),
            "{name}: {bar:#}"
        );
        // Everything fits, however narrow the monitor is.
        for island in bar["islands"].as_array().unwrap() {
            let [x, _, width, _] = numbers(island);
            assert!(x >= rect.left && x + width <= rect.right, "{name}: {bar:#}");
        }
    }
    assert!(bar.ask(&["quit"]).0);
    let log = bar.log();
    assert!(!log.contains("failed") && !log.contains("crashed"), "{log}");
}
