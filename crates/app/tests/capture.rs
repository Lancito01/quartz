//! That a program uses the microphone or a camera, on the running program: the sign beside the clock and the list on its
//! panel. Who does comes from a file here, as whoever uses the PC may be in a call.

mod common;

use common::*;
use serde_json::{Value, json};
use std::fs;
use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};

fn sign(status: &Value) -> Value {
    status["bars"][0]["lines"]["clock"]["signs"].clone()
}

fn part<'a>(status: &'a Value, id: &str) -> Option<&'a Value> {
    let parts = status["flyout"]["parts"].as_array()?;
    parts.iter().find(|part| part["id"] == id)
}

#[test]
fn it_says_who_listens_and_looks() {
    let _alone = alone();
    let file = std::env::temp_dir().join(format!("quartz-capture-{}.json", std::process::id()));
    let use_it = |all: Value| fs::write(&file, all.to_string()).unwrap();
    use_it(json!([]));
    let playing = json!({"app": "", "title": "A song", "position": 10, "end": 200}).to_string();
    let bar = Running::start(
        1,
        &[
            ("QUARTZ_PRETEND", "pointer"),
            ("QUARTZ_CAPTURE", file.to_str().unwrap()),
            ("QUARTZ_PLAYING", &playing),
        ],
    );
    let status = bar.until("the clock", |s| {
        let items = s["bars"][0]["items"].as_array();
        items.is_some_and(|all| all.iter().any(|one| one["item"] == "clock"))
    });
    assert_eq!(sign(&status), json!([]));

    let call = json!({"name": "Discord", "microphone": true});
    let mixer = json!({"name": "Wave Link", "microphone": true});
    let film = json!({"name": "Discord", "microphone": true, "camera": true});
    use_it(json!([call, mixer]));
    bar.until("the microphone", |s| sign(s) == json!(["Microphone"]));
    use_it(json!([film, mixer]));
    bar.until("both", |s| sign(s) == json!(["Microphone", "Camera"]));

    bar.picture("bar");

    // The panel follows while it's open.
    let (x, _) = bar.middle(Some("clock"));
    let left = numbers(&bar.status()["window"])[0];
    click_at(bar.input(), x - left, 20);
    let status = bar.until("the panel", |s| part(s, "user discord name").is_some());
    assert_eq!(
        part(&status, "user discord name").unwrap()["name"],
        "Discord, Microphone and camera"
    );
    for (look, skin, theme) in [
        ("solid-dark", "solid", "nord"),
        ("glass-light", "glass", "rose-pine-dawn"),
    ] {
        if std::env::var_os("TEST_PICTURES").is_some() {
            bar.set("skin", skin);
            bar.set("theme.preset", theme);
            bar.until(look, |s| s["skin"] == skin && s["flyout"]["theme"] == theme);
            bar.picture(look);
        }
    }

    // One that always listens is left off the bar, and still on the panel.
    let press = |id: &str| {
        let status = bar.settled();
        let [x, y, width, height] = numbers(&part(&status, id).unwrap()["place"]);
        let [left, top, ..] = numbers(&status["flyout"]["window"]);
        let window = handle(&status["flyout"]["handle"]);
        click_at(window, x + width / 2 - left, y + height / 2 - top);
    };
    press("user discord said");
    bar.until("only the other", |s| sign(s) == json!(["Microphone"]));
    press("user wave link said");
    let status = bar.until("neither", |s| sign(s) == json!([]));
    assert!(part(&status, "user discord name").is_some());
    press("user discord said");
    bar.until("the first again", |s| {
        sign(s) == json!(["Microphone", "Camera"])
    });

    use_it(json!([mixer]));
    let status = bar.until("the call over", |s| part(s, "user discord name").is_none());
    assert_eq!(sign(&status), json!([]));
    assert!(part(&status, "user wave link name").is_some());

    // Off, nobody is looked for.
    use_it(json!([film]));
    bar.until("the camera", |s| sign(s) == json!(["Microphone", "Camera"]));
    bar.set("home.capture", "false");
    let status = bar.until("nothing", |s| sign(s) == json!([]));
    assert!(part(&status, "user discord name").is_none());
    let window = handle(&status["flyout"]["handle"]);
    unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap() };
    _ = fs::remove_file(&file);
}
