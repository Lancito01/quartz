//! The home section on the running program: the pill, its panel, what's kept and who hears of it. What a timer, a round and the
//! list do by themselves is tested with the code.

mod common;

use common::{pointer::cost, *};
use serde_json::{Value, json};
use std::{fs, path::PathBuf, time::Duration};
use windows::Win32::{Foundation::*, UI::Input::KeyboardAndMouse::*, UI::WindowsAndMessaging::*};

const LONG: &str = "Something to do that goes on for much longer than there is room on the panel, to see where it's cut";
/// None of these may be in the status or the log.
const SECRETS: [&str; 6] = ["Pasta", "Tea", "Milk", "Bread", "Something to do", "שלום"];

fn now() -> i64 {
    std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as i64
}

fn send(window: HWND, message: u32, wparam: usize, (x, y): (i32, i32)) {
    let at = LPARAM(((y as isize & 0xffff) << 16) | (x as isize & 0xffff));
    unsafe { PostMessageW(Some(window), message, WPARAM(wparam), at).unwrap() };
}

struct Home {
    bar: Running,
    file: PathBuf,
}

impl Home {
    /// With `kept` in its file from before.
    fn start(port: u16, kept: &Value, more: &[(&str, &str)]) -> Self {
        let home = std::env::temp_dir().join(format!("quartz-test-{port}-{}", std::process::id()));
        fs::create_dir_all(&home).unwrap();
        let settings = json!({});
        fs::write(home.join("config.json"), settings.to_string()).unwrap();
        let file = home.join("home.json");
        fs::write(&file, kept.to_string()).unwrap();
        let logo = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/logo.ico");
        let playing = json!({"app": "", "title": "A song", "artist": "Someone", "position": 10, "end": 200, "cover": logo});
        let playing = playing.to_string();
        let mut all = vec![
            ("QUARTZ_PRETEND", "pointer"),
            ("QUARTZ_PLAYING", playing.as_str()),
        ];
        all.extend(more);
        let bar = Running::start(port, &all);
        bar.until("the section", |s| {
            let items = s["items"].as_array();
            items.is_some_and(|all| all.iter().any(|one| one["item"] == "clock"))
        });
        bar.settled();
        Self { bar, file }
    }

    fn kept(&self) -> Value {
        serde_json::from_str(&fs::read_to_string(&self.file).unwrap()).unwrap()
    }

    fn on_section(&self, message: u32, wparam: usize) {
        let (x, _) = self.bar.middle(Some("clock"));
        let left = numbers(&self.bar.status()["window"])[0];
        send(self.bar.input(), message, wparam, (x - left, 20));
    }

    fn open(&self) -> HWND {
        self.on_section(WM_LBUTTONDOWN, 1);
        self.on_section(WM_LBUTTONUP, 0);
        let status = self
            .bar
            .until("the panel", |s| s["flyout"]["kind"] == "Home");
        handle(&status["flyout"]["handle"])
    }

    /// The middle of a part in the panel's window.
    fn at(&self, id: &str) -> (i32, i32) {
        let status = self.bar.status();
        let flyout = &status["flyout"];
        let parts = flyout["parts"].as_array().unwrap();
        let part = parts.iter().find(|part| part["id"] == id);
        let part = part.unwrap_or_else(|| panic!("no {id} in {flyout:#}"));
        let [x, y, width, height] = numbers(&part["place"]);
        let [left, top, ..] = numbers(&flyout["window"]);
        (x + width / 2 - left, y + height / 2 - top)
    }

    fn click(&self, window: HWND, id: &str) {
        let (x, y) = self.at(id);
        click_at(window, x, y);
    }

    fn until(&self, what: &str, name: &str, wanted: Value) -> Value {
        self.bar.until(what, |s| s["clock"][name] == wanted)
    }

    fn looks(&self, case: &str, open: bool) {
        if std::env::var_os("TEST_PICTURES").is_none() {
            return;
        }
        for (look, skin, theme) in [
            ("neosoft-dark", "solid", "nord"),
            ("neosoft-light", "solid", "catppuccin-latte"),
            ("glass-dark", "glass", "nord"),
            ("glass-light", "glass", "rose-pine-dawn"),
        ] {
            self.bar.set("skin", skin);
            self.bar.set("theme.preset", theme);
            self.bar.until(look, |s| {
                s["skin"] == skin && s["theme"] == theme && (!open || s["flyout"]["theme"] == theme)
            });
            self.bar.picture(&format!("{case}-{look}"));
        }
    }
}

fn typed(window: HWND, text: &str) {
    for unit in text.encode_utf16() {
        send(window, WM_CHAR, unit.into(), (0, 0));
    }
}

fn key(window: HWND, key: VIRTUAL_KEY) {
    send(window, WM_KEYDOWN, key.0.into(), (0, 0));
}

#[test]
fn it_runs_ends_and_keeps_what_there_is() {
    let _alone = alone();
    let start = std::time::Instant::now();
    let front = unsafe { GetForegroundWindow() };
    let kept = json!({
        // It ended while Quartz was off, two hours ago.
        "timers": [{"id": 1, "name": "Pasta", "length": 60_000, "ends": now() - 7_200_000}],
        "todos": [
            {"id": 11, "text": "Bread"},
            {"id": 12, "text": LONG},
            {"id": 13, "text": "שלום לכם"},
            {"id": 14, "text": "Emoji \u{1f469}\u{200d}\u{1f4bb} and \u{1f600}"},
            {"id": 15, "text": "Bread again", "done": true},
        ],
        "later": 7,
    });
    let home = Home::start(1, &kept, &[]);
    let bar = &home.bar;

    // It says so on the pill, and nothing pops up beside the bar.
    let status = home.until("that it ended", "lit", json!(true));
    assert_eq!(status["clock"]["ended"], 1);
    // Too long ago to sound for.
    assert_eq!(status["clock"]["sounded"], json!([]));
    let pill = |s: &Value| s["bars"][0]["lines"]["clock"]["pill"].clone();
    let status = bar.until("the pill", |s| pill(s)["lit"] == true);
    assert_eq!(pill(&status)["left"], Value::Null);
    assert!(status["tip"].is_null(), "{}", status["tip"]);
    home.looks("ended", false);
    assert_eq!(home.kept()["later"], 7);

    // Another from a terminal, which is what a script would do.
    let (good, said) = bar.ask(&["timer", "5m", "Tea"]);
    assert!(good && said.contains("5 min"), "{said}");
    assert!(!bar.ask(&["timer", "soon"]).0);
    home.until("the timer", "running", json!(1));

    // Opened, it's seen. The first timer is gone once it closes again.
    let window = home.open();
    let status = home.until("it seen", "lit", json!(false));
    assert_eq!(status["flyout"]["keyed"], false);
    home.click(window, "focus start");
    let status = home.until("the round", "focus", json!("work"));
    // The timer ends first, so it's the one on the bar.
    let left = pill(&status)["left"].clone();
    assert!(
        ["5:00", "4:59", "4:58", "4:57"].contains(&left.as_str().unwrap()),
        "{left}"
    );
    // Its seconds go on while someone sees them.
    let focus = |s: &Value| {
        let parts = s["flyout"]["parts"].as_array().unwrap();
        let left = parts.iter().find(|part| part["id"] == "focus left");
        left.unwrap()["name"].clone()
    };
    let before = focus(&status);
    bar.until("the next second", |s| focus(s) != before);
    home.looks("panel", true);

    // Typed, and put on the list by Enter. The panel doesn't lose what's typed when something else changes.
    home.click(window, "list add");
    home.until("typing", "typing", json!(true));
    typed(window, "Milk \u{1f95b}x");
    key(window, VK_BACK);
    home.until("it typed", "typed", json!(6));
    home.looks("typing", true);
    // Selected with the pointer, from the start to past its end.
    let field = |s: &Value| {
        let parts = s["flyout"]["parts"].as_array().unwrap();
        numbers(&parts.iter().find(|part| part["id"] == "list add").unwrap()["place"])
    };
    let status = bar.status();
    let ([x, y, width, height], [left, top, ..]) =
        (field(&status), numbers(&status["flyout"]["window"]));
    let y = y + height / 2 - top;
    send(window, WM_LBUTTONDOWN, 1, (x - left + 2, y));
    send(window, WM_MOUSEMOVE, 1, (x - left + width - 3, y));
    send(window, WM_LBUTTONUP, 0, (x - left + width - 3, y));
    home.until("it selected", "caret", json!([6, 0]));
    key(window, VK_END);
    home.until("the caret at the end", "caret", json!([6, 6]));
    key(window, VK_RETURN);
    home.until("it on the list", "todos", json!(5));
    key(window, VK_ESCAPE);
    home.until("no typing", "typing", json!(false));
    // Ticked, deleted and brought back.
    home.click(window, "todo 11 tick");
    home.until("it ticked", "done", json!(2));
    home.click(window, "todo 12 delete");
    home.until("it gone", "todos", json!(3));
    home.click(window, "list undo");
    home.until("it back", "todos", json!(4));
    // Dragged by its row over the one below.
    let ((x, y), (_, to)) = (home.at("todo 12"), home.at("todo 14"));
    send(window, WM_LBUTTONDOWN, 1, (x, y));
    for step in 1..=10 {
        send(
            window,
            WM_MOUSEMOVE,
            1,
            (x, y + (to - y) * step / 10 + step / 3),
        );
    }
    bar.until("it held", |s| s["clock"]["held"].is_number());
    send(window, WM_LBUTTONUP, 0, (x, to + 3));
    bar.until("it put down", |s| s["clock"]["held"].is_null());
    let ids = || -> Vec<i64> {
        let kept = home.kept();
        let all = kept["todos"].as_array().unwrap().iter();
        all.filter(|todo| todo["done"] != true)
            .map(|todo| todo["id"].as_i64().unwrap())
            .collect()
    };
    let order = ids();
    assert_eq!(order[1..], [13, 14, 12], "{order:?}");
    // By keys: F6 isn't one of its own, and Delete takes the row the keyboard is on.
    key(window, VK_ESCAPE);
    bar.until("it closed", |s| s["flyout"].is_null());
    home.until("the old one gone", "timers", json!(1));

    // Two write: what the other one added comes in, and what's here stays.
    let mut theirs = home.kept();
    theirs["todos"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": 99, "text": "Bread from elsewhere"}));
    fs::write(&home.file, theirs.to_string()).unwrap();
    home.until("theirs", "todos", json!(5));

    // The middle button pauses it, and the wheel goes on to the round.
    home.on_section(WM_MBUTTONDOWN, 0x10);
    home.on_section(WM_MBUTTONUP, 0);
    bar.until("it paused", |s| pill(s)["paused"] == true);
    home.looks("paused", false);
    let before = pill(&bar.status())["left"].clone();
    home.on_section(WM_MOUSEMOVE, 0);
    home.on_section(WM_MOUSEWHEEL, (-120i32 as u16 as usize) << 16);
    let status = bar.until("the round on it", |s| pill(s)["left"] != before);
    assert_eq!(pill(&status)["paused"], false);
    home.looks("runs", false);

    // A file that isn't one is kept, and what was here is written again.
    fs::write(&home.file, "{\"todos\": [{\"id\": 1, \"te").unwrap();
    std::thread::sleep(Duration::from_millis(50));
    // The keys: 26 opens, 27 the timer, 28 the round, in the order of `Shortcut::ALL`.
    let number = |of: quartz_core::keys::Shortcut| {
        quartz_core::keys::Shortcut::ALL
            .iter()
            .position(|one| *one == of)
            .unwrap()
            + 1
    };
    send(
        bar.main(),
        WM_HOTKEY,
        number(quartz_core::keys::Shortcut::ToggleFocus),
        (0, 0),
    );
    home.until("no round", "focus", Value::Null);
    let wrong = home.file.with_file_name("home.json.wrong-1");
    bar.soon("the wrong one kept", || wrong.exists());
    assert!(fs::read_to_string(wrong).unwrap().ends_with("\"te"));
    assert_eq!(home.kept()["todos"].as_array().unwrap().len(), 7);
    // Opened by a key it still doesn't take the focus in a test.
    send(
        bar.main(),
        WM_HOTKEY,
        number(quartz_core::keys::Shortcut::OpenCalendar),
        (0, 0),
    );
    bar.until("it by a key", |s| {
        s["flyout"]["kind"] == "Home" && s["flyout"]["keyed"] == true
    });

    let status = bar.status().to_string();
    let log = bar.log();
    for secret in SECRETS {
        assert!(
            !status.contains(secret) && !log.contains(secret),
            "{secret}: {log}"
        );
    }
    assert!(!log.contains("failed") && !log.contains("crashed"), "{log}");
    assert_eq!(
        unsafe { GetForegroundWindow() },
        front,
        "a test took the focus"
    );
    if std::env::var_os("TEST_PICTURES").is_none() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "{:?}",
            start.elapsed()
        );
    }
}

/// With 200 of them, one is dragged up and down by a mouse that says where it is a thousand times a second.
#[test]
fn a_long_list_is_dragged_smoothly() {
    let _alone = alone();
    let todos: Vec<Value> = (0..200)
        .map(|n| json!({"id": n + 100, "text": format!("Number {n} of the many")}))
        .collect();
    let kept = json!({"todos": todos});
    let home = Home::start(2, &kept, &[("QUARTZ_PACE", "1")]);
    let bar = &home.bar;
    let window = home.open();
    std::thread::sleep(Duration::from_millis(400));
    let (x, y) = home.at("todo 102");
    let (_, low) = home.at("todo 105");
    // Asked last, as each answer begins the measuring again.
    let [_, top, ..] = numbers(&bar.status()["flyout"]["window"]);
    send(window, WM_LBUTTONDOWN, 1, (x, y));
    // The place across says the one down, as that's what's kept of each move.
    let pointer = common::pointer::moves(window, 2.0, |at| {
        let along = (at / 0.5).rem_euclid(2.0);
        let along = if along > 1.0 { 2.0 - along } else { along };
        let to = y + (f64::from(low - y) * along) as i32;
        (x + to - y, to)
    });
    let cost = cost("a row of 200", bar, &pointer, x - y - top);
    send(window, WM_LBUTTONUP, 0, (x, y));
    bar.until("it put down", |s| s["clock"]["held"].is_null());
    let slow = if cfg!(debug_assertions) { 8.0 } else { 1.0 };
    assert!(cost.animations < 4.0, "{}", cost.animations);
    assert!(cost.turn[0] < slow, "{:?}", cost.turn);
    assert!(cost.waited[0] < 50.0, "{:?}", cost.waited);
}

#[test]
fn the_next_event_is_on_the_bar_and_on_the_panel() {
    let _alone = alone();
    let file = std::env::temp_dir().join(format!("quartz-next-{}.ics", std::process::id()));
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs() as i64;
    let write = |minutes: i64| {
        let at = now + minutes * 60;
        let day = quartz_core::calendar::Day::from_number(at.div_euclid(86_400));
        let (hour, minute) = (at.rem_euclid(86_400) / 3600, at.rem_euclid(3600) / 60);
        let start = format!(
            "{}{:02}{:02}T{hour:02}{minute:02}00Z",
            day.year, day.month, day.day
        );
        let event = format!("BEGIN:VEVENT\nDTSTART:{start}\nSUMMARY:Dentist\nEND:VEVENT");
        std::fs::write(&file, format!("BEGIN:VCALENDAR\n{event}\nEND:VCALENDAR\n")).unwrap();
    };
    write(30);
    let home = Home::start(3, &json!({}), &[]);
    let bar = &home.bar;
    bar.set("clock.calendars", file.to_str().unwrap());
    let pill = |s: &Value| {
        s["bars"][0]["lines"]["clock"]["pill"]["left"]
            .as_str()
            .map(str::to_owned)
    };
    let shown = bar.until("the event on the bar", |s| pill(s).is_some());
    let left = pill(&shown).unwrap();
    assert!(
        ["28 min", "29 min", "30 min"].contains(&left.as_str()),
        "{left}"
    );
    bar.picture("bar");
    home.open();
    bar.until("the event on the panel", |s| {
        let parts = s["flyout"]["parts"].as_array();
        parts.is_some_and(|parts| {
            // Under tomorrow in the last half hour of a day.
            let is_event = |p: &&Value| ["event 1", "event 2"].iter().any(|id| p["id"] == *id);
            let mut names = parts.iter().filter(is_event);
            names.any(|p| p["name"].as_str().unwrap_or_default().ends_with("Dentist"))
        })
    });
    bar.picture("panel");
    // Moved to where it isn't soon any more.
    write(180);
    bar.until("only the button", |s| pill(s).is_none());
    std::fs::remove_file(&file).unwrap();
}

/// Nothing is heard: a test only writes down what would be.
#[test]
fn it_sounds_when_a_timer_ends_and_when_an_event_begins() {
    let _alone = alone();
    let file = std::env::temp_dir().join(format!("quartz-sound-{}.ics", std::process::id()));
    let begins = now().div_euclid(1000) + 7;
    let day = quartz_core::calendar::Day::from_number(begins.div_euclid(86_400));
    let second = begins.rem_euclid(86_400);
    let start = format!(
        "{}{:02}{:02}T{:02}{:02}{:02}Z",
        day.year,
        day.month,
        day.day,
        second / 3600,
        second / 60 % 60,
        second % 60
    );
    let event = format!("BEGIN:VEVENT\nDTSTART:{start}\nSUMMARY:Dentist\nEND:VEVENT");
    fs::write(&file, format!("BEGIN:VCALENDAR\n{event}\nEND:VCALENDAR\n")).unwrap();
    let kept = json!({"timers": [{"id": 1, "name": "", "length": 60_000, "ends": now() + 4000}]});
    let home = Home::start(3, &kept, &[]);
    home.bar.set("clock.calendars", file.to_str().unwrap());
    home.until("the timer's", "sounded", json!(["Ended"]));
    // It rings until that's seen or dismissed, and nothing else sounds meanwhile: off and on ends it here.
    home.until("it ringing", "ringing", json!(true));
    home.bar.set("home.sound", "false");
    home.until("it quiet", "ringing", json!(false));
    home.bar.set("home.sound", "true");
    home.until("the event's", "sounded", json!(["Ended", "Begins"]));
    home.bar.set("home.sound", "false");
    assert!(home.bar.ask(&["timer", "1s"]).0);
    home.until("it end", "ended", json!(2));
    assert_eq!(
        home.bar.status()["clock"]["sounded"],
        json!(["Ended", "Begins"])
    );
    fs::remove_file(&file).unwrap();
}

/// The line around the clock's group while a timer runs, on each kind of island. Looked at in the pictures.
#[test]
fn the_line_around_the_group_runs_down() {
    let _alone = alone();
    let home = Home::start(4, &json!({}), &[]);
    let bar = &home.bar;
    bar.set("home.border", "true");
    bar.set("home.sound", "false");
    let pill = |s: &Value| s["bars"][0]["lines"]["clock"]["pill"].clone();
    for (case, edge, attached) in [
        ("floating", "top", "false"),
        ("attached", "top", "true"),
        ("attached-below", "bottom", "true"),
    ] {
        bar.set("bar.direction", edge);
        bar.set("bar.attached", attached);
        assert!(bar.ask(&["timer", "20s", "Tea"]).0);
        bar.until("the pill", |s| !pill(s).is_null());
        bar.settled();
        for (at, after) in [("start", 0), ("half", 9), ("end", 6)] {
            std::thread::sleep(Duration::from_secs(after));
            bar.picture(&format!("{case}-{at}"));
        }
        bar.until("it over", |s| pill(s)["lit"] == true);
        // Seen, and gone once the panel closes again.
        let window = home.open();
        home.until("it seen", "lit", json!(false));
        key(window, VK_ESCAPE);
        home.until("it gone", "timers", json!(0));
    }
}
