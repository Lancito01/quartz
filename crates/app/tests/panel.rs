//! The settings window on the real program: parts dragged between the bar's map and the box of hidden ones, a setting that this
//! GlazeWM can't do, and the marks and the logo that go with the theme.

mod common;
#[allow(dead_code)]
#[path = "../../platform/tests/server/mod.rs"]
mod server;

use common::{Running, alone, monitor, numbers};
use serde_json::{Value, json};
use server::Client;
use std::net::TcpListener;
use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};

fn post(bar: &Running, message: u32, down: usize, (x, y): (i32, i32)) {
    let at = LPARAM(((y as isize) << 16) | (x as isize & 0xffff));
    unsafe { PostMessageW(Some(bar.settings()), message, WPARAM(down), at).unwrap() };
}

fn middle(bar: &Running, name: &str) -> (i32, i32) {
    let [x, y, width, height] = bar.place(name);
    (x + width / 2, y + height / 2)
}

fn open(bar: &Running, page: &str) {
    assert!(bar.ask(&["settings"]).0);
    bar.until("the settings", |s| !s["settings"].is_null());
    bar.click(&format!("page {page}"));
    bar.until(page, |s| s["settings"]["page"] == page);
}

fn on_the_bar(status: &Value, item: &str) -> bool {
    let items = status["items"].as_array().unwrap();
    items.iter().any(|one| one["item"] == item)
}

fn calm(bar: &Running) {
    let log = bar.log();
    assert!(!log.contains("failed") && !log.contains("crashed"), "{log}");
}

#[test]
fn parts_are_dragged_between_the_bar_and_the_box() {
    let _alone = alone();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let bar = Running::start(
        listener.local_addr().unwrap().port(),
        &[("QUARTZ_PRETEND", "pointer")],
    );
    let mut glaze = Client::accept(&listener);
    glaze.greet();
    glaze.send(&server::monitors(&monitor().0, &["1", "2"], "1"));
    bar.until("the bar", |s| on_the_bar(s, "memory"));
    open(&bar, "sections");
    let drag = |from: &str, to: (i32, i32), case: Option<&str>| {
        let (x, y) = middle(&bar, from);
        post(&bar, WM_LBUTTONDOWN, 1, (x, y));
        for step in 1..=10 {
            let at = (x + (to.0 - x) * step / 10, y + (to.1 - y) * step / 10);
            post(&bar, WM_MOUSEMOVE, 1, at);
        }
        if let Some(case) = case {
            bar.settings_picture(case);
        }
        post(&bar, WM_LBUTTONUP, 0, to);
    };
    let has = |s: &Value, name: &str| s["settings"]["places"][name].is_array();
    bar.settings_picture("some-hidden");

    let into = middle(&bar, "hidden.sections");
    drag("arrangement=memory", into, Some("into-the-box"));
    bar.until("the memory hidden", |s| {
        !on_the_bar(s, "memory")
            && has(s, "hidden.sections=memory")
            && !has(s, "arrangement=memory")
    });
    // Before the clock, which is in another group than it was.
    let [x, y, _, height] = bar.place("arrangement=clock");
    drag(
        "hidden.sections=memory",
        (x - 3, y + height / 2),
        Some("out-of-the-box"),
    );
    let status = bar.until("the memory shown", |s| {
        on_the_bar(s, "memory") && !has(s, "hidden.sections=memory")
    });
    let items = status["items"].as_array().unwrap();
    let find = |item: &str| items.iter().find(|one| one["item"] == item).unwrap();
    let (memory, clock) = (find("memory"), find("clock"));
    assert_eq!(memory["island"], clock["island"]);
    assert!(memory["x"].as_f64() < clock["x"].as_f64());

    // Two that are joined are on a pill, and go together.
    bar.set(
        "arrangement",
        r#"{"left":null,"middle":[["workspaces","clock","media","volume"]],"right":null}"#,
    );
    bar.set("media.joinClock", "true");
    bar.until("the pill", |s| s["settings"]["pill"].is_array());
    for theme in ["catppuccin-latte", "catppuccin-mocha"] {
        bar.set("theme.preset", theme);
        std::thread::sleep(std::time::Duration::from_millis(500));
        bar.settings_picture(&format!("joined-{theme}"));
    }
    let [x, y, width, height] = bar.place("arrangement=volume");
    let half = bar.place("arrangement=media")[0] - bar.place("arrangement=clock")[0];
    let to = (x + width + half / 2, y + height / 2);
    drag("arrangement=media", to, Some("joined-held"));
    bar.until("both moved", |s| {
        let order = s["settings"]["bar"].as_array().unwrap();
        let there = [json!("volume"), json!("clock"), json!("media")];
        order.windows(3).any(|three| three == there)
    });

    // The workspaces take the sign for click-through along, so that's asked first.
    bar.until("it saved", |s| s["saved"] == true);
    bar.set("bar.clickThrough", "true");
    let sign = |s: &Value| s["beside"]["through"].is_array();
    bar.until("the sign", sign);
    let asked = |s: &Value| s["settings"]["question"].is_string();
    let into = middle(&bar, "hidden.sections");
    let before = bar.status()["undo"].clone();
    drag("arrangement=workspaces", into, None);
    bar.until("the question", asked);
    bar.settings_picture("question");
    bar.click("question=keep");
    let status = bar.until("no question", |s| !asked(s));
    assert!(on_the_bar(&status, "workspaces") && sign(&status));
    assert_eq!(status["undo"], before);
    drag("arrangement=workspaces", into, None);
    bar.until("the question again", asked);
    bar.click("question=hide");
    bar.until("both gone", |s| {
        !asked(s) && !on_the_bar(s, "workspaces") && !sign(s)
    });
    calm(&bar);
}

#[test]
fn a_setting_glazewm_cannot_do_is_greyed_and_says_why() {
    let _alone = alone();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let bar = Running::start(
        listener.local_addr().unwrap().port(),
        &[("QUARTZ_PRETEND", "pointer")],
    );
    // One that has no such event, and then one that does.
    let connect = |known: bool| {
        let mut glaze = Client::accept(&listener);
        glaze.greet();
        glaze.send(&server::sizes(known));
        glaze.send(&server::monitors(&monitor().0, &["1", "2"], "1"));
        bar.until("its answer", |s| s["sizes"] == known);
        glaze
    };
    let old = connect(false);
    bar.set("autoTiling", "true");
    open(&bar, "tiling");
    let greyed = |s: &Value| {
        let all = s["settings"]["greyed"].as_array();
        all.is_some_and(|all| all.contains(&json!("liveWindowSizes")))
    };
    let says = |s: &Value, what: &str| {
        let tip = s["settings"]["tip"].as_str().unwrap_or_default();
        tip.contains(what)
    };
    bar.until("it greyed", greyed);
    let there = middle(&bar, "liveWindowSizes");
    let before = bar.status()["undo"].clone();
    bar.click("liveWindowSizes");
    post(&bar, WM_MOUSEMOVE, 0, there);
    let status = bar.until("why", |s| says(s, "#1485") && says(s, "change of focus"));
    assert_eq!(status["undo"], before);
    bar.settings_picture("greyed");

    // Gone, it says that instead, without the pointer moving.
    drop(old);
    bar.until("it's gone", |s| greyed(s) && says(s, "can't be reached"));
    let _new = connect(true);
    bar.until("it can", |s| !greyed(s) && says(s, "can do this"));
    bar.click("liveWindowSizes");
    bar.until("it changed", |s| s["undo"] != before);
    calm(&bar);
}

#[test]
fn the_theme_lists_and_the_logo_show_what_was_picked() {
    let _alone = alone();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let bar = Running::start(
        listener.local_addr().unwrap().port(),
        &[("QUARTZ_PRETEND", "pointer")],
    );
    let mut glaze = Client::accept(&listener);
    glaze.greet();
    glaze.send(&server::monitors(&monitor().0, &["1", "2"], "1"));
    bar.until("the bar", |s| on_the_bar(s, "clock"));
    open(&bar, "appearance");
    let icon = || unsafe { SendMessageW(bar.settings(), WM_GETICON, Some(WPARAM(1)), None).0 };
    let usual = icon();
    assert_eq!(bar.status()["logo"], "tau");
    bar.click("palette.family=nord");
    bar.until("nord", |s| {
        s["settings"]["drawn"]["palette.family"] == "nord" && s["logo"] == "nord"
    });
    assert!(icon() != 0 && icon() != usual);

    bar.until("it saved", |s| s["saved"] == true);
    bar.set("theme.adaptive", "true");
    // Nord goes to its other side by what's behind the bar, and this window with it.
    bar.until("its logo", |s| {
        ["nord", "nord-light"].contains(&s["logo"].as_str().unwrap_or_default())
            && s["themes"].as_array().unwrap().contains(&s["logo"])
    });
    bar.click("palette.family=rose-pine");
    bar.until("the variants", |s| {
        s["settings"]["places"]["palette.dark"].is_array()
    });
    bar.click("palette.dark=rose-pine-moon");
    bar.until("the moon", |s| {
        s["settings"]["drawn"]["palette.dark"] == "rose-pine-moon"
    });
    bar.until("its logo", |s| {
        ["rose-pine-dawn", "rose-pine-moon"].contains(&s["logo"].as_str().unwrap_or_default())
            && s["themes"].as_array().unwrap().contains(&s["logo"])
    });
    bar.settings_picture("lists");
    // One with a dark side only doesn't adapt, and says so.
    bar.click("palette.family=monokai");
    bar.until("monokai", |s| s["logo"] == "monokai");
    let settings = &bar.status()["settings"];
    let before = settings["drawn"]["palette.side"].clone();
    let greyed = settings["greyed"].as_array().unwrap();
    for path in ["palette.side", "theme.adaptive"] {
        assert!(greyed.contains(&path.into()), "{greyed:?}");
    }
    bar.click("palette.side=light");
    std::thread::sleep(std::time::Duration::from_millis(400));
    let status = bar.status();
    assert_eq!(status["settings"]["drawn"]["palette.side"], before);
    assert_eq!(status["logo"], "monokai");
    bar.settings_picture("one-side");
    // The window has as much of the tint as the bar.
    bar.set("skin", "glass");
    for tint in ["0.5", "1"] {
        bar.set("glass.tint", tint);
        std::thread::sleep(std::time::Duration::from_millis(500));
        bar.settings_picture(&format!("tint-{tint}"));
    }
    assert_eq!(numbers(&bar.status()["window"])[0], monitor().1.left);
    calm(&bar);
}

#[test]
fn the_first_look_at_the_sections_explains_pinning() {
    let _alone = alone();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let bar = Running::start(
        listener.local_addr().unwrap().port(),
        &[("QUARTZ_PRETEND", "pointer")],
    );
    let mut glaze = Client::accept(&listener);
    glaze.greet();
    glaze.send(&server::monitors(&monitor().0, &["1", "2"], "1"));
    bar.until("the bar", |s| on_the_bar(s, "memory"));
    let explained = bar.home.join("pins-explained");
    std::fs::remove_file(&explained).unwrap();
    open(&bar, "sections");
    bar.until("the tutorial", |s| s["settings"]["tutorial"] == true);
    std::thread::sleep(std::time::Duration::from_millis(600));
    bar.settings_picture("tutorial");
    let clock = middle(&bar, "arrangement=clock");
    post(&bar, WM_LBUTTONDOWN, 1, clock);
    post(&bar, WM_LBUTTONUP, 0, clock);
    bar.until("it done", |s| s["settings"]["tutorial"] == false);
    assert!(explained.exists());
    post(&bar, WM_MBUTTONUP, 0, clock);
    bar.until("the pin", |s| s["settings"]["pin"] == "clock");
    bar.settings_picture("pinned");
    bar.set("media.joinClock", "true");
    bar.set(
        "arrangement",
        r#"{"left":null,"middle":[["workspaces","clock","media","volume"]],"right":null}"#,
    );
    bar.until("the pill", |s| s["settings"]["pill"].is_array());
    bar.settings_picture("joined");
    calm(&bar);
}
