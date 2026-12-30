//! The tray's section and flyout, with made-up icons from a file: the real tray stays as it is, and so do the programs in it.

mod common;

use common::{pointer::*, *};
use quartz_core::settings::Settings;
use serde_json::{Value, json};
use std::{
    fs,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use windows::Win32::{
    Foundation::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

/// What's dragged, in a colour that nothing else has.
const DRAGGED: &str = "#ff00dd";

fn icon(id: u32, tip: &str, color: &str) -> Value {
    json!({"id": id, "tip": tip, "color": color})
}

fn usual() -> Vec<Value> {
    vec![
        icon(1, "Mail\n3 new", "#4a90d9"),
        icon(2, "Chat", "#7b61d9"),
        icon(3, "Drag me", DRAGGED),
        icon(4, "Sync 45%", "#3fae6a"),
        icon(5, "Backup", "#d98b3f"),
        icon(7, "Music", "#d94a5c"),
        icon(8, "Notes", "#e0b83a"),
        icon(9, "Shield", "#39a9b8"),
    ]
}

/// The keys of what's drawn on the bar, and how much each shows.
fn drawn(status: &Value) -> Vec<(String, f64)> {
    let all = status["tray"].as_array().unwrap().iter();
    let mut all: Vec<_> = all
        .map(|one| {
            let number = |at: usize| one[1][at].as_f64().unwrap();
            (one[0].as_str().unwrap().to_owned(), number(0), number(2))
        })
        .collect();
    all.sort_by(|a, b| a.1.total_cmp(&b.1));
    all.into_iter()
        .map(|(key, _, shows)| (key, shows))
        .collect()
}

fn keys(status: &Value) -> Vec<String> {
    drawn(status).into_iter().map(|(key, _)| key).collect()
}

/// The middle of an icon on the bar, along the screen.
fn on_bar(status: &Value, key: &str) -> f64 {
    let mut all = status["tray"].as_array().unwrap().iter();
    let one = all.find(|one| one[0] == key).unwrap();
    one[1][0].as_f64().unwrap() + one[1][1].as_f64().unwrap() / 2.0
}

fn part<'a>(status: &'a Value, id: &str) -> Option<&'a Value> {
    let mut parts = status["flyout"]["parts"].as_array()?.iter();
    parts.find(|part| part["id"] == id)
}

/// The middle of an icon on the flyout, in its window.
fn on_sheet(status: &Value, key: &str) -> (i32, i32) {
    let part = part(status, &format!("icon {key}")).unwrap_or_else(|| panic!("{key}: {status:#}"));
    let [x, y, width, height] = numbers(&part["place"]);
    let [left, top, ..] = numbers(&status["flyout"]["window"]);
    (x + width / 2 - left, y + height / 2 - top)
}

/// What was done to icons, without where, which is checked against where the icon was.
fn done(status: &Value) -> Vec<String> {
    let all = status["pretended"].as_array().unwrap().iter();
    all.map(|one| one.as_str().unwrap().to_owned()).collect()
}

#[test]
fn icons_are_clicked_pinned_and_dragged() {
    let _alone = alone();
    let file = std::env::temp_dir().join(format!("quartz-tray-{}.json", std::process::id()));
    let give = |icons: Vec<Value>| {
        let new = file.with_extension("new");
        fs::write(&new, json!({ "icons": icons }).to_string()).unwrap();
        fs::rename(new, &file).unwrap();
    };
    give(usual());
    let bar = Running::start(
        1,
        &[
            ("QUARTZ_PRETEND", "pointer"),
            ("QUARTZ_PACE", "1"),
            ("QUARTZ_PLAYING", r#"{"app": "", "title": "A song"}"#),
            ("QUARTZ_TRAY", file.to_str().unwrap()),
        ],
    );
    bar.until("the bar", |s| !s["volume"]["percent"].is_null());
    // It's off, so nothing reads along.
    assert_eq!(bar.status()["trayIcons"]["on"], false);
    let saved = |path: &str| {
        let text = fs::read_to_string(bar.home.join("config.json")).unwrap_or_default();
        quartz_core::form::value(&Settings::read(&text).0, path)
    };
    bar.set("tray.pinned", r#"["mail","gone","sync"]"#);
    bar.set("sections.tray", "\"auto\"");
    let status = bar.until("the pins", |s| keys(s) == ["pin mail", "pin sync", "more"]);
    assert_eq!(status["trayIcons"]["real"], false);
    bar.settled();

    // Each button is passed on, to where the icon is, and the light and the tip say which it is.
    let input = bar.input();
    let status = bar.status();
    let [left, top, _, tall] = numbers(&status["window"]);
    let mail = on_bar(&status, "pin mail");
    let at = (mail as i32 - left, tall / 2);
    post(input, WM_MOUSEMOVE, at);
    let status = bar.until("the light", |s| drawn(s)[0].1 == 1.0);
    let shows = drawn(&status);
    assert!(shows[0].1 == 1.0 && shows[1].1 < 0.9, "{shows:?}");
    let press = |window, at| {
        post(window, WM_LBUTTONDOWN, at);
        post(window, WM_LBUTTONUP, at);
    };
    press(input, at);
    post(input, WM_LBUTTONDBLCLK, at);
    post(input, WM_LBUTTONUP, at);
    post(input, WM_MBUTTONDOWN, at);
    post(input, WM_RBUTTONUP, at);
    let status = bar.until("the clicks", |s| done(s).len() >= 4);
    let middle = numbers(&status["islands"][0]);
    let there = format!("at {},{}", mail.round() as i32, middle[1] + middle[3] / 2);
    let clicked = done(&status);
    for (one, click) in clicked.iter().zip(["left", "double", "middle", "right"]) {
        assert!(
            one.starts_with(&format!("tray {click} mail at ")),
            "{clicked:?}"
        );
        let [x, y] = [0, 1].map(|n| {
            let place = one.rsplit(' ').next().unwrap();
            place.split(',').nth(n).unwrap().parse::<i32>().unwrap()
        });
        assert!((x - mail as i32).abs() <= 1, "{one} instead of {there}");
        assert!(
            (y - middle[1] - middle[3] / 2).abs() <= 1,
            "{one} instead of {there}"
        );
    }
    assert_eq!(clicked.len(), 4);
    assert!(top <= middle[1]);

    bar.picture("bar");
    bar.set("tray.invertIcons", "true");
    bar.picture("inverted");
    bar.set("tray.invertIcons", "false");

    // The rest is on the flyout, where the keys do the same.
    let more = (on_bar(&status, "more") as i32 - left, tall / 2);
    press(input, more);
    let status = bar.until("the flyout", |s| s["flyout"]["kind"] == "Tray");
    let window = handle(&status["flyout"]["handle"]);
    std::thread::sleep(Duration::from_millis(300));
    press(window, on_sheet(&status, "chat"));
    post(window, WM_RBUTTONUP, on_sheet(&status, "chat"));
    let key = |key: VIRTUAL_KEY| unsafe {
        PostMessageW(Some(window), WM_KEYDOWN, WPARAM(key.0.into()), LPARAM(0)).unwrap()
    };
    key(VK_RETURN);
    unsafe { PostMessageW(Some(window), WM_CONTEXTMENU, WPARAM(0), LPARAM(-1)) }.unwrap();
    let status = bar.until("more clicks", |s| done(s).len() >= 8);
    let clicks: Vec<_> = done(&status)[4..]
        .iter()
        .map(|one| one.split(" at ").next().unwrap().to_owned())
        .collect();
    assert_eq!(
        clicks,
        [
            "tray left chat",
            "tray right chat",
            "tray key chat",
            "tray menu chat"
        ]
    );

    for (case, skin, theme) in [
        ("neosoft-dark", "solid", "nord"),
        ("neosoft-light", "solid", "catppuccin-latte"),
        ("glass-dark", "glass", "nord"),
        ("glass-light", "glass", "rose-pine-dawn"),
    ] {
        if std::env::var_os("TEST_PICTURES").is_none() && case != "glass-light" {
            continue;
        }
        bar.set("skin", skin);
        bar.set("theme.preset", theme);
        bar.until(case, |s| s["flyout"]["theme"] == theme);
        bar.picture(case);
    }
    std::thread::sleep(Duration::from_millis(300));

    // Dragged to and fro by a fast mouse, only it moves.
    let status = bar.status();
    let window = handle(&status["flyout"]["handle"]);
    let from = on_sheet(&status, "drag me");
    let [x, _, width, _] = numbers(&status["flyout"]["place"]);
    let [window_left, window_top, ..] = numbers(&status["flyout"]["window"]);
    let (low, high) = (x - window_left + width / 8, x - window_left + width * 7 / 8);
    let scale = status["scale"].as_f64().unwrap();
    // Above the hole in the middle of it.
    let row = window_top + from.1 - (4.5 * scale) as i32;
    let line = RECT {
        left: x,
        right: x + width,
        top: row,
        bottom: row + 1,
    };
    let finished = AtomicBool::new(false);
    let rgb = [0xff, 0x00, 0xdd];
    let long = f64::from(high - low);
    let start = f64::from(from.0 - low) / long;
    let along = |at: f64| {
        let along = (start + at / 0.5).rem_euclid(2.0);
        low + (long * if along > 1.0 { 2.0 - along } else { along }) as i32
    };
    bar.status();
    let recording = bar.record("dragging an icon");
    let (pointer, seen) = std::thread::scope(|all| {
        let watching = all.spawn(|| watch(line, rgb, &finished));
        post(window, WM_LBUTTONDOWN, from);
        let pointer = moves(window, 1.5, |at| (along(at), from.1));
        finished.store(true, Ordering::SeqCst);
        (pointer, watching.join().unwrap())
    });
    recording.finish();
    let cost = cost("an icon", &bar, &pointer, -window_left);
    assert_eq!(bar.status()["flyout"]["carried"], "drag me");
    let shifted: Vec<_> = seen
        .iter()
        .map(|(at, along)| (*at, along + f64::from(x - window_left)))
        .collect();
    let late = behind(&pointer, &shifted);
    let mut places = shifted.clone();
    places.dedup_by_key(|(_, x)| *x);
    println!(
        "on the screen: {} places in {} looks, {late:.1?} ms behind",
        places.len(),
        seen.len()
    );
    let slow = if cfg!(debug_assertions) { 8.0 } else { 1.0 };
    assert!(cost.turn[0] < slow, "{:?}", cost.turn);
    assert!(cost.animations < 4.0, "{}", cost.animations);
    assert!(cost.waited[0] < 50.0, "{:?}", cost.waited);
    assert!(
        seen.len() >= 10 && places.len() * 2 > seen.len(),
        "{places:?}"
    );
    assert!(late[0] < 100.0, "{late:?}");

    // Escape puts it back. Let go between the pins it's pinned there, and a change of the file from outside, right after it
    // and before it's written, is kept too.
    key(VK_ESCAPE);
    let status = bar.until("it back", |s| s["flyout"]["carried"].is_null());
    assert!(!status["flyout"].is_null() && keys(&status).len() == 3);
    post(window, WM_LBUTTONUP, from);
    std::thread::sleep(Duration::from_millis(300));
    let to = on_sheet(&bar.status(), "sync");
    post(window, WM_LBUTTONDOWN, from);
    for step in 1..=4 {
        let at = |from: i32, to: i32| from + (to - from) * step / 4;
        post(window, WM_MOUSEMOVE, (at(from.0, to.0), at(from.1, to.1)));
    }
    bar.until("it over the pins", |s| {
        s["flyout"]["carried"] == "drag me" && on_sheet(s, "sync").0 > to.0
    });
    bar.picture("dragging");
    post(window, WM_LBUTTONUP, to);
    let pins = ["pin mail", "pin drag me", "pin sync", "more"];
    bar.until("it pinned", |s| keys(s) == pins);
    bar.set("bar.margin", "9");
    bar.soon("both changes in the file", || {
        saved("tray.pinned") == json!(["mail", "drag me", "sync", "gone"])
            && saved("bar.margin") == 9.0
    });
    let status = bar.until("both of them shown", |s| {
        s["saved"] == true && keys(s) == pins
    });
    assert_eq!(status["flyout"]["kind"], "Tray");

    // Its program ends while it's dragged, another's icon and name change, and there are many more.
    post(window, WM_LBUTTONDOWN, on_sheet(&status, "drag me"));
    post(window, WM_MOUSEMOVE, on_sheet(&status, "chat"));
    bar.until("it lifted", |s| s["flyout"]["carried"] == "drag me");
    let mut icons = usual();
    icons.remove(2);
    icons[0] = icon(1, "Mail\nNothing new", "#ffffff");
    icons.extend((10..50).map(|id| {
        icon(
            id,
            &format!("App {}", char::from(b'A' + (id - 10) as u8 % 26)),
            "#888888",
        )
    }));
    give(icons);
    let status = bar.until("it gone", |s| {
        keys(s) == ["pin mail", "pin sync", "more"] && s["flyout"]["carried"].is_null()
    });
    assert!(part(&status, "icon drag me").is_none());
    assert_eq!(
        part(&status, "icon mail").unwrap()["name"],
        "Mail\nNothing new"
    );
    assert!(part(&status, "icon app z 2").is_none() && part(&status, "icon app b 2").is_some());
    post(window, WM_CAPTURECHANGED, (0, 0));
    bar.picture("many");

    // Another program that stands in for the tray is said, and it comes back once that's gone.
    let taken = json!({"icons": [], "trouble": "taken"});
    fs::write(&file, taken.to_string()).unwrap();
    let status = bar.until("why there's none", |s| keys(s) == ["more"]);
    let said = |s: &Value| {
        part(s, "nothing").is_some_and(|part| part["name"] == "Another program shows the tray")
    };
    assert!(said(&status), "{status:#}");
    bar.picture("taken");
    give(usual());
    bar.until("them again", |s| !said(s) && keys(s).len() == 4);

    // While clicks go through, the pins stay and what can only be clicked goes.
    bar.set("bar.clickThrough", "true");
    bar.until("only the pins", |s| keys(s) == &pins[..3]);
    bar.set("bar.clickThrough", "false");
    bar.set("sections.tray", "false");
    let status = bar.until("nothing", |s| s["trayIcons"]["on"] == false);
    assert!(keys(&status).is_empty());
    if std::env::var_os("TEST_PICTURES").is_some() {
        assert!(bar.ask(&["settings"]).0);
        bar.until("the settings", |s| !s["settings"].is_null());
        for (page, name) in [
            ("sections", "hidden.sections=tray"),
            ("config", "startup.on"),
        ] {
            bar.click(&format!("page {page}"));
            bar.until(page, |s| s["settings"]["page"] == page);
            let [x, y, width, height] = bar.place(name);
            if page == "sections" {
                let window = bar.settings();
                let [to_x, to_y, ..] = bar.place("arrangement=clock");
                post(window, WM_LBUTTONDOWN, (x + width / 2, y + height / 2));
                for step in 1..=4 {
                    let at = |from: i32, to: i32| from + (to - from) * step / 4;
                    post(window, WM_MOUSEMOVE, (at(x, to_x), at(y, to_y)));
                }
                post(window, WM_LBUTTONUP, (to_x, to_y));
                bar.until("the question", |s| s["settings"]["question"].is_string());
            }
            bar.settings_picture(page);
        }
    }
    let log = bar.log();
    assert!(!log.contains("failed") && !log.contains("crashed"), "{log}");
    _ = fs::remove_file(file);
}
