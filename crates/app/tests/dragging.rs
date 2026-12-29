//! Parts and groups dragged over the settings window's picture of the bar by a mouse that says where it is a thousand times a
//! second: what each move costs, and how far behind the pointer what's held is, on the screen itself.

mod common;
#[allow(dead_code)]
#[path = "../../platform/tests/server/mod.rs"]
mod server;

use common::{Running, alone, monitor, numbers, pointer::*};
use quartz_core::{panel::PART, settings::Settings};
use serde_json::json;
use server::Client;
use std::{
    fs,
    net::TcpListener,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};

#[test]
fn what_is_dragged_stays_with_a_fast_pointer() {
    let _alone = alone();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let home = std::env::temp_dir().join(format!("quartz-test-{port}-{}", std::process::id()));
    fs::create_dir_all(&home).unwrap();
    let settings = json!({
        "skin": "glass", "glass": {"backdrop": "live"},
        "theme": {"adaptive": true, "preset": "nord"},
    });
    fs::write(home.join("config.json"), settings.to_string()).unwrap();
    let logo = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/logo.ico");
    let playing = json!({"app": "", "title": "A song", "position": 10, "end": 200, "cover": logo});
    let bar = Running::start(
        port,
        &[
            ("QUARTZ_PRETEND", "pointer"),
            ("QUARTZ_PACE", "1"),
            ("QUARTZ_PLAYING", &playing.to_string()),
        ],
    );
    let mut glaze = Client::accept(&listener);
    glaze.greet();
    glaze.send(&server::monitors(&monitor().0, &["1", "2"], "1"));
    bar.until("the player", |s| {
        let items = s["items"].as_array();
        items.is_some_and(|all| all.iter().any(|one| one["item"] == "media"))
    });
    assert!(bar.ask(&["settings"]).0);
    bar.until("the settings", |s| !s["settings"].is_null());
    bar.click("page sections");
    let status = bar.until("the sections", |s| s["settings"]["page"] == "sections");
    std::thread::sleep(Duration::from_millis(400));
    let window = bar.settings();
    unsafe {
        let how = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, how).unwrap();
    }
    let mut on = RECT::default();
    unsafe { GetWindowRect(window, &mut on) }.unwrap();

    let place = |name: &str| numbers(&status["settings"]["places"][name]);
    let [left, _, width, _] = place("arrangement");
    let part = place("arrangement=cpu");
    let scale = f64::from(part[2]) / f64::from(PART);
    let (x, y) = (part[0] + part[2] / 2, part[1] + part[3] / 2);
    // From where it's taken to one end, to the other and so on, each way in half a second.
    let sweep = |from: i32| {
        let (low, high) = (left + width / 12, left + width - width / 12);
        move |at: f64| {
            let long = f64::from(high - low);
            let start = f64::from(from - low) / long;
            let along = (start + at / 0.5).rem_euclid(2.0);
            low + (long * if along > 1.0 { 2.0 - along } else { along }) as i32
        }
    };
    bar.status();

    // Over the plate's upper part, where its icon isn't.
    let above = y - (11.0 * scale) as i32;
    let line = RECT {
        left: on.left,
        right: on.right,
        top: on.top + above,
        bottom: on.top + above + 1,
    };
    let theme = Settings::read(&settings.to_string()).0.theme();
    let plate = theme.bg.mix(theme.text, 0.14);
    let bytes = plate.bytes();
    let done = AtomicBool::new(false);
    let recording = bar.record("nothing dragged");
    std::thread::sleep(Duration::from_secs(1));
    recording.finish();
    let recording = bar.record("dragging a part");
    let (pointer, seen) = std::thread::scope(|all| {
        let watching = all.spawn(|| watch(line, bytes, &done));
        post(window, WM_LBUTTONDOWN, (x, y));
        let along = sweep(x);
        let pointer = moves(window, 2.0, |at| (along(at), y));
        done.store(true, Ordering::SeqCst);
        (pointer, watching.join().unwrap())
    });
    recording.finish();
    let half = part[2] / 2;
    let part = cost("a part", &bar, &pointer, half);
    let late = behind(&pointer, &seen);
    let mut places = seen.clone();
    places.dedup_by_key(|(_, x)| *x);
    println!(
        "on the screen: {} places in {} looks, {late:.1?} ms behind",
        places.len(),
        seen.len()
    );

    // Down into the box and back up, ten times.
    let into = place("hidden.sections");
    let (box_y, along) = (into[1] + into[3] / 2, sweep(x));
    let pointer = moves(window, 1.0, |at| {
        let down = (at * 10.0) as i32 % 2 == 1;
        (along(at), if down { box_y } else { y })
    });
    let into = cost("into the box", &bar, &pointer, half);
    post(window, WM_CAPTURECHANGED, (0, 0));
    bar.until("it back", |s| s["settings"]["dragging"] == false);
    bar.status();

    let group = place("arrangement=group 3");
    let (x, y) = (group[0] + group[2] / 2, group[1] + group[3] - 5);
    post(window, WM_LBUTTONDOWN, (x, y));
    let along = sweep(x);
    let recording = bar.record("dragging a group");
    let pointer = moves(window, 2.0, |at| (along(at), y));
    recording.finish();
    let group = cost("a group", &bar, &pointer, group[2] / 2);
    post(window, WM_CAPTURECHANGED, (0, 0));
    // Sliders and the field of colours change a setting with each move, and all of the bar with it.
    for (page, name) in [("layout", "bar.groupGap"), ("appearance", "colour.field")] {
        bar.click(&format!("page {page}"));
        bar.until("the page", |s| s["settings"]["page"] == page);
        if page == "appearance" {
            bar.click("theme.colors=accent");
            bar.until("the field", |s| !s["settings"]["places"][name].is_null());
        }
        std::thread::sleep(Duration::from_millis(400));
        let [x, y, width, height] = numbers(&bar.status()["settings"]["places"][name]);
        let along = move |at: f64| x + ((width - 1) as f64 * (0.5 - 0.5 * (at * 6.0).cos())) as i32;
        post(window, WM_LBUTTONDOWN, (x, y + height / 2));
        let recording = bar.record(name);
        let pointer = moves(window, 1.0, |at| (along(at), y + height / 2));
        recording.finish();
        let cost = cost(name, &bar, &pointer, 0);
        // With each colour the whole page was made again: 2000 animations, and 0.3 seconds.
        assert!(cost.animations < 400.0, "{name}: {}", cost.animations);
        post(window, WM_LBUTTONUP, (x, y + height / 2));
    }
    // Before, it stood still on the screen until it was let go, and each move started some 32 to 41 animations.
    let slow = if cfg!(debug_assertions) { 8.0 } else { 1.0 };
    for (what, cost) in [("part", &part), ("into the box", &into), ("group", &group)] {
        assert!(cost.animations < 4.0, "{what}: {}", cost.animations);
        assert!(cost.turn[0] < slow, "{what}: {:?}", cost.turn);
        assert!(cost.waited[0] < 50.0, "{what}: {:?}", cost.waited);
    }
    assert!(seen.len() >= 10, "{} looks", seen.len());
    assert!(places.len() * 2 > seen.len(), "{places:?}");
    assert!(late[0] < 100.0, "{late:?}");
    let log = bar.log();
    assert!(!log.contains("failed") && !log.contains("crashed"), "{log}");
}
