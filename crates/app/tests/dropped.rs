//! Widgets dropped in as a DLL: asked for, run in their box, and unable to take Quartz with them.

mod common;

use common::*;
use serde_json::{Value, json};
use std::{
    fs,
    net::TcpListener,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};
use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};

fn settings(bar: &Running) {
    assert!(bar.ask(&["settings"]).0);
    bar.until("the settings", |s| !s["settings"].is_null());
    bar.click("page config");
    bar.until("the Config page", |s| s["settings"]["page"] == "config");
}

/// Clicks a button of the Config page, once it's there.
fn press(bar: &Running, button: &str) {
    bar.until(button, |s| s["settings"]["places"][button].is_array());
    bar.click(button);
}

fn close(bar: &Running) {
    unsafe { PostMessageW(Some(bar.settings()), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap() };
    bar.until("closed", |s| s["settings"].is_null());
}

/// Longer than `until` waits, for what takes a widget's five seconds twice.
fn after_a_while(bar: &Running, what: &str, wanted: impl Fn(&Value) -> bool) {
    let start = Instant::now();
    while !wanted(&bar.status()) {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "never saw {what}\n{}",
            bar.log()
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn times(log: &str, what: &str) -> usize {
    log.matches(what).count()
}

#[test]
fn one_waits_for_a_yes_runs_boxed_and_cannot_take_quartz_with_it() {
    let _turn = alone();
    let probe = fs::read(dll("probe-widget")).unwrap();
    // Somewhere it could reach, if it could reach anything.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let bar = Running::start(43, &[("QUARTZ_PROBE", &address)]);
    bar.until("the bar", |s| s["items"].is_array());

    drop_in(&bar, "probe.dll", &probe);
    bar.until("it waits", |s| s["probe"]["loaded"] == false);
    allow(&bar, "probe");
    // A new one isn't on the bar until it's dragged there.
    bar.until("loaded, off the bar", |s| {
        s["probe"]["loaded"] == true && s["probe"]["shown"] == false
    });
    bar.set("sections.probe", "true");
    let status = bar.until("it runs", |s| {
        s["probe"]["reach"].is_object() && s["probe"]["shown"] == true
    });
    assert_eq!(
        status["probe"]["reach"],
        json!({"reads": false, "connects": false, "starts": false, "windows": false}),
        "what it can do from inside"
    );
    assert!(listener.accept().is_err(), "it got through to us");
    bar.picture("allowed");

    // What it keeps goes through Quartz, and without a permission nothing goes out.
    bar.set("widgets.probe.do", "keep hello");
    bar.until("kept", |_| {
        fs::read_to_string(bar.home.join("kept/probe.json")).is_ok_and(|text| text == "hello")
    });
    bar.set("widgets.probe.do", &format!("fetch http://{address}/"));
    bar.until("refused", |s| {
        s["probe"]["said"]
            .as_str()
            .is_some_and(|said| said != "hello")
    });
    assert!(listener.accept().is_err(), "it was let through");

    // Each way of failing: started once more, and the second time it stays off. Quartz answers all along.
    for (how, said) in [
        ("panic", "told to panic"),
        ("fault", "a fault in its code"),
        ("hang", "didn't answer"),
    ] {
        let before = times(&bar.log(), said);
        bar.set("widgets.probe.do", how);
        after_a_while(&bar, how, |s| s["probe"]["loaded"] == false);
        after_a_while(&bar, "off for good", |_| {
            times(&bar.log(), said) >= before + 2
        });
        bar.until("off", |s| {
            s["probe"]["loaded"] == false && s["probe"]["shown"] == false
        });
        bar.set("widgets.probe.do", "");
        settings(&bar);
        press(&bar, "It stopped working");
        bar.until("on again", |s| {
            s["probe"]["loaded"] == true && s["probe"]["shown"] == true
        });
        close(&bar);
    }

    // Another file under the same name is asked about again, and one that's taken out is gone.
    let mut other = probe.clone();
    other.push(0);
    drop_in(&bar, "probe.dll", &other);
    bar.until("asked again", |s| s["probe"]["loaded"] == false);
    fs::remove_file(bar.home.join("widgets/probe.dll")).unwrap();
    bar.until("gone", |s| s["probe"].is_null());
}

#[test]
fn what_the_template_makes_builds_and_runs() {
    let _turn = alone();
    let bar = Running::start(45, &[("QUARTZ_PRETEND", "pointer")]);
    bar.until("the bar", |s| s["items"].is_array());
    let target = Path::new(env!("CARGO_BIN_EXE_quartz"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let kit = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("widget");
    let made = Command::new(env!("CARGO_BIN_EXE_quartz"))
        .args(["widget", "new", "my-counter"])
        .env("QUARTZ_KIT", kit)
        .current_dir(&bar.home)
        .output()
        .unwrap();
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );
    let folder = bar.home.join("my-counter");
    let built = Command::new(env!("CARGO"))
        .args(["build", "--release", "--offline", "-j", "4", "--target-dir"])
        .arg(target.join("template"))
        .current_dir(&folder)
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .status();
    assert!(built.unwrap().success());
    let dll = fs::read(target.join("template/release/my_counter.dll")).unwrap();
    println!("the template's DLL is {} KB", dll.len() / 1024);
    drop_in(&bar, "my_counter.dll", &dll);
    allow(&bar, "my-counter");
    bar.set("sections.my-counter", "true");
    bar.until("it's on the bar", |s| {
        s["my-counter"]["count"] == 0 && s["my-counter"]["shown"] == true
    });

    bar.settled();
    let (x, _) = bar.middle(Some("my-counter"));
    let at =
        LPARAM(((20isize) << 16) | ((x - numbers(&bar.status()["window"])[0]) as isize & 0xffff));
    let send =
        |message| unsafe { PostMessageW(Some(bar.input()), message, WPARAM(0), at).unwrap() };
    send(WM_MBUTTONDOWN);
    send(WM_MBUTTONUP);
    bar.until("counted", |s| s["my-counter"]["count"] == 1);
    send(WM_LBUTTONDOWN);
    send(WM_LBUTTONUP);
    bar.until("its flyout", |s| {
        s["flyout"]["parts"]
            .as_array()
            .is_some_and(|parts| parts.iter().any(|part| part["id"] == "reset"))
    });
    bar.picture("flyout");
}
