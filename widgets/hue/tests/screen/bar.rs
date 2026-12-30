//! The Hue lights: connecting, the widget on the bar and its flyout, with a stand-in bridge on this PC. No real one is
//! ever asked.

use crate::common::*;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex},
};
use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};

#[derive(Default)]
struct Bridge {
    lights: Value,
    /// Every change that was asked for, as its path and body.
    changes: Vec<(String, Value)>,
    /// How often a key was asked for.
    asked: u32,
}

fn light(name: &str, on: bool) -> Value {
    json!({"name": name, "state": {"on": on, "bri": 127, "hue": 8000, "sat": 200, "ct": 300,
        "colormode": "hs", "reachable": true}})
}

fn answer(bridge: &Mutex<Bridge>, stream: TcpStream) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let mut length = 0;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let line = line.to_ascii_lowercase();
        if let Some(value) = line.strip_prefix("content-length:") {
            length = value.trim().parse().unwrap_or(0);
        }
        if line.trim().is_empty() {
            break;
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let body: Value = serde_json::from_slice(&body).unwrap_or_default();
    let mut words = first.split(' ');
    let (method, path) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
    let mut bridge = bridge.lock().unwrap();
    let (status, said) = match (method, path) {
        ("POST", "/api") => {
            bridge.asked += 1;
            // The button is pressed after the first time of asking.
            if bridge.asked == 1 {
                (200, json!([{"error": {"type": 101}}]))
            } else {
                (200, json!([{"success": {"username": "key"}}]))
            }
        }
        ("GET", "/api/key/lights") => (200, bridge.lights.clone()),
        ("PUT", path) if path.starts_with("/api/key/") => {
            let all = path.ends_with("/groups/0/action");
            let one = path.split('/').nth(4).unwrap_or_default().to_owned();
            for (id, light) in bridge.lights.as_object_mut().unwrap() {
                if all || *id == one {
                    for (name, value) in body.as_object().unwrap() {
                        light["state"][name] = value.clone();
                    }
                    // As a real one says which of the two it shows.
                    for (set, mode) in [("ct", "ct"), ("xy", "xy")] {
                        if body.get(set).is_some() {
                            light["state"]["colormode"] = json!(mode);
                        }
                    }
                }
            }
            bridge.changes.push((path.to_owned(), body));
            (200, json!([]))
        }
        _ => (404, json!([])),
    };
    drop(bridge);
    let said = said.to_string();
    write!(
        reader.get_mut(),
        "HTTP/1.1 {status} x\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{said}",
        said.len()
    )
}

/// With so many lights, and its address.
fn bridge(lights: usize) -> (Arc<Mutex<Bridge>>, String) {
    let names = ["Ceiling", "Desk", "Shelf"];
    let all = (1..=lights).map(|id| {
        let name = names.get(id - 1).map(|name| (*name).to_owned());
        let name = name.unwrap_or_else(|| format!("Spot {id}"));
        (id.to_string(), light(&name, id != 3))
    });
    let bridge = Arc::new(Mutex::new(Bridge {
        lights: Value::Object(all.collect()),
        ..Bridge::default()
    }));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let served = bridge.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let bridge = served.clone();
            std::thread::spawn(move || answer(&bridge, stream));
        }
    });
    (bridge, address)
}

fn post(window: HWND, message: u32, (x, y): (i32, i32)) {
    let at = LPARAM(((y as isize & 0xffff) << 16) | (x as isize & 0xffff));
    unsafe { PostMessageW(Some(window), message, WPARAM(0), at).unwrap() };
}

fn click(window: HWND, at: (i32, i32)) {
    post(window, WM_LBUTTONDOWN, at);
    post(window, WM_LBUTTONUP, at);
}

fn middle_click(window: HWND, at: (i32, i32)) {
    post(window, WM_MBUTTONDOWN, at);
    post(window, WM_MBUTTONUP, at);
}

fn part<'a>(flyout: &'a Value, id: &str) -> Option<&'a Value> {
    let parts = flyout["parts"].as_array()?;
    parts.iter().find(|part| part["id"] == id)
}

/// Where a part of the open flyout is, `across` it from its left, in the flyout's window.
fn at(bar: &Running, id: &str, across: f32) -> (HWND, (i32, i32)) {
    let status = bar.until(id, |s| part(&s["flyout"], id).is_some());
    let flyout = &status["flyout"];
    let [x, y, width, height] = numbers(&part(flyout, id).unwrap()["place"]);
    let [left, top, ..] = numbers(&flyout["window"]);
    let x = x + (width as f32 * across) as i32;
    (handle(&flyout["handle"]), (x - left, y + height / 2 - top))
}

fn press(bar: &Running, id: &str) {
    let (window, place) = at(bar, id, 0.5);
    click(window, place);
}

/// The last change the bridge was asked for is this.
fn changed(bar: &Running, bridge: &Mutex<Bridge>, path: &str, body: Value) {
    let wanted = (format!("/api/key/{path}"), body);
    bar.soon(&format!("{wanted:?}"), || {
        bridge.lock().unwrap().changes.last() == Some(&wanted)
    });
}

/// A click in the middle of the widget, in the window that takes the pointer.
fn widget(bar: &Running) -> (i32, i32) {
    let (x, _) = bar.middle(Some("hue"));
    (x - numbers(&bar.status()["window"])[0], 20)
}

#[test]
fn the_same_source_dropped_in_as_a_dll_works_through_quartz() {
    let _alone = alone();
    let (bridge, address) = bridge(2);
    let bar = Running::start(44, &[("QUARTZ_PRETEND", "pointer"), ("QUARTZ_HUE", &address)]);
    bar.until("the bar", |_| true);
    drop_in(&bar, "hue-too.dll", &std::fs::read(dll("hue-widget")).unwrap());
    bar.until("it waits", |s| s["hue-too"]["loaded"] == false);
    allow(&bar, "hue-too");
    bar.until("it runs", |s| s["hue-too"]["loaded"] == true);
    bar.set("sections.hue-too", "true");
    assert!(bar.ask(&["settings"]).0);
    bar.until("the settings", |s| !s["settings"].is_null());
    bar.click("page sections");
    // The page is drawn a moment after the click that asks for it.
    bar.until("its place on the page", |s| s["settings"]["places"]["arrangement=hue-too"].is_array());
    bar.click("arrangement=hue-too");
    bar.until("its button", |s| s["settings"]["places"]["Bridge"].is_array());
    bar.click("Bridge");
    let status = bar.until("connected", |s| {
        s["hue-too"]["connected"] == true && s["hue-too"]["lights"] == 2 && s["hue-too"]["shown"] == true
    });
    assert_eq!((&status["hue-too"]["percent"], &status["hue"]["shown"]), (&json!(50), &json!(false)));
    post(bar.settings(), WM_CLOSE, (0, 0));
    bar.until("closed", |s| s["settings"].is_null());
    let kept = std::fs::read_to_string(bar.home.join("kept/hue-too.json")).unwrap();
    assert!(kept.contains("key") && !bar.log().contains("\"key\""));
    bar.settled();

    // Its flyout, and what's done on it, with the events the bridge is asked for.
    let (x, _) = bar.middle(Some("hue-too"));
    click(bar.input(), (x - numbers(&bar.status()["window"])[0], 20));
    bar.until("the flyout", |s| part(&s["flyout"], "hue light 2 power").is_some());
    bar.picture("flyout");
    press(&bar, "hue all power");
    changed(&bar, &bridge, "groups/0/action", json!({"on": false}));
    bar.until("all off", |s| s["hue-too"]["on"] == 0);
}

#[test]
fn a_bridge_is_connected_and_its_lights_are_switched() {
    let _alone = alone();
    let (bridge, address) = bridge(3);
    let bar = Running::start(41, &[("QUARTZ_PRETEND", "pointer"), ("QUARTZ_HUE", &address)]);
    bar.until("the bar", |_| true);
    let status = bar.settled();
    // Nothing of it is there before a bridge is.
    assert_eq!(status["hue"]["shown"], false);

    assert!(bar.ask(&["settings"]).0);
    bar.until("the settings", |s| !s["settings"].is_null());
    bar.click("page sections");
    bar.click("arrangement=hue");
    bar.until("the button", |s| {
        s["settings"]["places"]["Bridge"].is_array()
    });
    bar.click("Bridge");
    bar.until("connected", |s| {
        s["hue"]["connected"] == true && s["hue"]["lights"] == 3
    });
    bar.settings_picture("connected");
    let kept = std::fs::read_to_string(bar.home.join("hue.json")).unwrap();
    assert!(kept.contains("key") && !bar.log().contains("\"key\""));
    post(bar.settings(), WM_CLOSE, (0, 0));
    bar.until("closed", |s| s["settings"].is_null());

    let status = bar.until("the widget", |s| s["hue"]["shown"] == true);
    assert_eq!(status["hue"]["percent"], 50);
    bar.settled();
    bar.picture("widget");
    // The middle button switches all of them, and back.
    middle_click_down(&bar);
    changed(&bar, &bridge, "groups/0/action", json!({"on": false}));
    bar.until("all off", |s| s["hue"]["on"] == 0);
    middle_click_down(&bar);
    changed(&bar, &bridge, "groups/0/action", json!({"on": true}));
    bar.until("all on", |s| s["hue"]["on"] == 3);

    // The wheel over it dims each light by a notch.
    post(bar.input(), WM_MOUSEMOVE, widget(&bar));
    let down = WPARAM(((-120i16 as u16) as usize) << 16);
    unsafe { PostMessageW(Some(bar.input()), WM_MOUSEWHEEL, down, LPARAM(0)).unwrap() };
    bar.until("dimmer", |s| s["hue"]["percent"] == 45);
    changed(&bar, &bridge, "lights/3/state", json!({"on": true, "bri": 114}));
    click(bar.input(), widget(&bar));
    bar.until("the flyout", |s| part(&s["flyout"], "hue light 3 power").is_some());
    bar.picture("flyout");
    // All of them at once, from the first tile.
    press(&bar, "hue swatch 5");
    changed(
        &bar,
        &bridge,
        "groups/0/action",
        json!({"on": true, "xy": [0.1508, 0.063]}),
    );
    let (window, place) = at(&bar, "hue bright", 0.999);
    click(window, place);
    changed(&bar, &bridge, "groups/0/action", json!({"on": true, "bri": 254}));
    press(&bar, "hue all power");
    changed(&bar, &bridge, "groups/0/action", json!({"on": false}));
    bar.until("all off", |s| s["hue"]["on"] == 0);
    // One by one: the switch, and the middle button anywhere on it.
    press(&bar, "hue light 2 power");
    changed(&bar, &bridge, "lights/2/state", json!({"on": true}));
    bar.until("one on", |s| s["hue"]["on"] == 1);
    let (window, place) = at(&bar, "hue light 2 open", 0.5);
    middle_click(window, place);
    changed(&bar, &bridge, "lights/2/state", json!({"on": false}));
    bar.until("it's off", |s| s["hue"]["on"] == 0);

    press(&bar, "hue light 1 open");
    bar.until("its page", |s| part(&s["flyout"], "hue back").is_some());
    // The rim of the wheel at the right is a quarter of the way round.
    let (window, place) = at(&bar, "hue wheel", 0.999);
    click(window, place);
    // The page's light is off, and picking a colour turns it on.
    bar.soon("a colour", || {
        let changes = &bridge.lock().unwrap().changes;
        changes.last().is_some_and(|(path, body)| {
            path.ends_with("/lights/1/state") && body["xy"].is_array() && body["on"] == true
        })
    });
    bar.until("one on", |s| s["hue"]["on"] == 1);
    bar.picture("light");
    press(&bar, "hue mode white");
    bar.until("the whites", |s| part(&s["flyout"], "hue whites").is_some());
    press(&bar, "hue whites");
    // The middle of the disc is between the two ends, to a pixel.
    bar.soon("a white", || {
        let changes = &bridge.lock().unwrap().changes;
        changes.last().and_then(|(_, body)| body["ct"].as_u64()).is_some_and(|ct| (324..=329).contains(&ct))
    });
    bar.until("its knob", |s| part(&s["flyout"], "hue whites").is_some_and(|disc| disc["value"].is_array()));
    bar.settled();
    bar.picture("white");
    press(&bar, "hue back");
    bar.until("the list", |s| part(&s["flyout"], "hue all power").is_some());
    press(&bar, "hue all more");
    bar.until("all colors", |s| part(&s["flyout"], "hue mode color").is_some());
    bar.picture("all");
}

/// The bar takes the middle button as it goes down.
fn middle_click_down(bar: &Running) {
    post(bar.input(), WM_MBUTTONDOWN, widget(bar));
    post(bar.input(), WM_MBUTTONUP, widget(bar));
}

#[test]
fn many_lights_scroll() {
    let _alone = alone();
    let (_bridge, address) = bridge(30);
    let home = std::env::temp_dir().join(format!("quartz-test-42-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let kept = json!({"address": address, "key": "key"}).to_string();
    std::fs::write(home.join("hue.json"), kept).unwrap();
    let bar = Running::start(42, &[("QUARTZ_PRETEND", "pointer"), ("QUARTZ_HUE", &address)]);
    bar.until("the lights", |s| s["hue"]["lights"] == 30);
    bar.settled();
    click(bar.input(), widget(&bar));
    let status = bar.until("the flyout", |s| !s["flyout"].is_null());
    assert_eq!(status["flyout"]["scrolls"], true);
    bar.picture("flyout");
}
