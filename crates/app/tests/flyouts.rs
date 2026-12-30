//! The flyouts of the running program: opening, using and closing them with the pointer, the keyboard and a screen reader.
//! What's in them is tested with the code, and nothing here changes the sound or a player.

mod common;

use common::*;
use serde_json::{Value, json};
use std::{
    sync::Once,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::*,
    System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
    UI::{
        Accessibility::*, Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*,
        WindowsAndMessaging::*,
    },
};
use windows_core::Interface;

/// Put in place of the real ones, which stay as they are.
const DEVICES: &str = r#"[
    {"id": "tv", "name": "TV", "about": "HDMI", "percent": 100},
    {"id": "desk", "name": "Speakers", "about": "Realtek(R) Audio", "percent": 24, "default": true},
    {"id": "mic", "name": "Microphone", "about": "Webcam", "input": true, "percent": 80, "default": true}
]"#;

/// A bar with a pretended pointer and sound, with its volume there.
fn bar(more: &[(&str, &str)]) -> Running {
    let mut all = vec![("QUARTZ_PRETEND", "pointer"), ("QUARTZ_DEVICES", DEVICES)];
    all.extend(more);
    let bar = Running::start(1, &all);
    bar.until("the volume", |s| !s["volume"]["percent"].is_null());
    bar.settled();
    bar
}

fn click_section(bar: &Running, item: &str) {
    let (x, _) = bar.middle(Some(item));
    let left = numbers(&bar.status()["window"])[0];
    click_at(bar.input(), x - left, 20);
}

fn open(bar: &Running, item: &str) -> Value {
    click_section(bar, item);
    bar.until("the flyout", |s| !s["flyout"].is_null())["flyout"].clone()
}

fn closed(bar: &Running, window: HWND) {
    bar.until("it closed", |s| s["flyout"].is_null());
    bar.soon("its window gone", || {
        !unsafe { IsWindow(Some(window)) }.as_bool()
    });
}

fn part<'a>(flyout: &'a Value, name: &str) -> &'a Value {
    let parts = flyout["parts"].as_array().unwrap();
    let part = parts
        .iter()
        .find(|part| part["name"] == name || part["id"] == name);
    part.unwrap_or_else(|| panic!("no {name} in {flyout:#}"))
}

/// The clock moves with what someone plays, and what's open on it moves along.
const SONG: &str =
    r#"{"app": "", "title": "A song", "artist": "Someone", "position": 10, "end": 200}"#;

/// The middle of a part, in the flyout's window.
fn at(flyout: &Value, name: &str) -> (i32, i32) {
    let [x, y, width, height] = numbers(&part(flyout, name)["place"]);
    let [left, top, ..] = numbers(&flyout["window"]);
    (x + width / 2 - left, y + height / 2 - top)
}

fn post(window: HWND, message: u32, wparam: usize, (x, y): (i32, i32)) {
    let at = LPARAM(((y as isize & 0xffff) << 16) | (x as isize & 0xffff));
    unsafe { PostMessageW(Some(window), message, WPARAM(wparam), at).unwrap() };
}

fn key(window: HWND, key: VIRTUAL_KEY) {
    post(window, WM_KEYDOWN, key.0.into(), (0, 0));
}

#[test]
fn it_opens_beside_its_section_and_closes_every_way_there_is() {
    let _alone = alone();
    let bar = bar(&[]);
    let (name, rect) = monitor();
    let front = unsafe { GetForegroundWindow() };
    let flyout = open(&bar, "volume");
    let window = handle(&flyout["handle"]);
    assert_eq!(flyout["monitor"], name.as_str());

    // On its own monitor, around the section, and just clear of the bar.
    let status = bar.status();
    let scale = status["scale"].as_f64().unwrap();
    let place = numbers(&flyout["place"]);
    let [_, top, _, height] = numbers(&status["islands"][0]);
    let gap = (10.0 * scale).round() as i32;
    if top < (rect.top + rect.bottom) / 2 {
        assert_eq!(place[1], top + height + gap);
    } else {
        assert_eq!(place[1] + place[3], top - gap);
    }
    let middle = bar.middle(Some("volume")).0;
    let room = rect.right - gap - middle - place[2] / 2;
    let off = (place[0] + place[2] / 2 - middle).abs();
    assert!(off <= 1 || room <= 1, "{off} off with room for {room}");
    assert!(place[0] + place[2] <= rect.right - gap && place[0] >= rect.left + gap);
    assert_eq!(
        unsafe { GetForegroundWindow() },
        front,
        "a test took the focus"
    );

    // Its shadow falls on the bar, which keeps its clicks there.
    let hits = |(x, y): (i32, i32)| {
        let at = LPARAM(((y as isize & 0xffff) << 16) | (x as isize & 0xffff));
        unsafe { SendMessageW(window, WM_NCHITTEST, None, Some(at)) }.0 as i32
    };
    let edge = if top < (rect.top + rect.bottom) / 2 {
        top + height - 3
    } else {
        top + 3
    };
    let [_, shade, _, tall] = numbers(&flyout["window"]);
    assert!(
        (shade..shade + tall).contains(&edge),
        "the shadow isn't on the bar"
    );
    assert_eq!(hits((middle, edge)), HTTRANSPARENT);
    assert_eq!(hits((middle, place[1] + place[3] / 2)), HTCLIENT as i32);

    // Its own section, a place on the bar with nothing there, Escape, another window in front, being hidden, and the menu's Alt+F4.
    click_section(&bar, "volume");
    closed(&bar, window);
    let ways: [&dyn Fn(HWND); 6] = [
        // Far from every island.
        &|_| {
            post(bar.input(), WM_LBUTTONDOWN, 1, (5, 20));
            post(bar.input(), WM_LBUTTONUP, 0, (-5, -5));
        },
        &|window| key(window, VK_ESCAPE),
        &|window| post(window, WM_ACTIVATE, WA_INACTIVE as usize, (0, 0)),
        &|window| post(window, WM_CLOSE, 0, (0, 0)),
        &|window| click_at(window, 1, 1),
        &|_| assert!(bar.ask(&["hide"]).0),
    ];
    for close in ways {
        let window = handle(&open(&bar, "volume")["handle"]);
        close(window);
        closed(&bar, window);
    }
    assert_eq!(bar.status()["pretended"], json!([]));
    assert!(!bar.log().contains("failed"), "{}", bar.log());
}

#[test]
fn everything_on_it_works_by_pointer_keyboard_and_screen_reader() {
    let _alone = alone();
    let bar = bar(&[]);
    let flyout = open(&bar, "volume");
    let window = handle(&flyout["handle"]);
    let value = |s: &Value, name: &str| part(&s["flyout"], name)["value"].clone();
    let level = |s: &Value| value(s, "desk level").as_f64().unwrap();
    let done = |s: &Value, what: &str| {
        let all = s["pretended"].as_array().unwrap();
        all.last().is_some_and(|last| last == what)
    };

    // The pointer: a click mutes, a drag goes on outside of the window, and the wheel goes in steps.
    let (x, y) = at(&flyout, "desk mute");
    post(window, WM_MOUSEMOVE, 0, (x, y));
    bar.until("the tip", |s| s["tip"] == "Mute");
    click_at(window, x, y);
    bar.until("the other tip", |s| s["tip"] == "Unmute");
    bar.until("it muted", |s| {
        value(s, "desk mute") == true && done(s, "mute desk")
    });
    let (x, y) = at(&flyout, "desk level");
    post(window, WM_LBUTTONDOWN, 1, (x, y));
    // Turning it up is asking to hear it.
    let status = bar.until("the middle", |s| {
        level(s) == 50.0 && value(s, "desk mute") == false
    });
    assert_eq!(status["tip"], Value::Null, "a slider says enough");
    post(window, WM_MOUSEMOVE, 1, (x + 2000, y + 500));
    bar.until("the end", |s| {
        level(s) == 100.0 && done(s, "level desk 100")
    });
    post(window, WM_LBUTTONUP, 0, (x + 2000, y + 500));
    post(window, WM_MOUSEMOVE, 0, (x, y));
    post(
        window,
        WM_MOUSEWHEEL,
        ((-120i32 as u16) as usize) << 16,
        (0, 0),
    );
    bar.until("a step", |s| level(s) == 95.0);
    let (x, y) = at(&flyout, "tv use");
    click_at(window, x, y);
    bar.until("another device", |s| {
        value(s, "tv use") == true && value(s, "desk use") == false && done(s, "use tv")
    });

    // The keyboard: the first Tab shows where it is, and the next go on.
    assert_eq!(bar.status()["flyout"]["keyed"], false);
    key(window, VK_TAB);
    let on = |name: &str| {
        bar.until(name, |s| {
            s["flyout"]["focus"] == name && s["flyout"]["keyed"] == true
        })
    };
    on("tv use");
    key(window, VK_TAB);
    on("tv mute");
    key(window, VK_SPACE);
    bar.until("the key muted", |s| {
        value(s, "tv mute") == true && done(s, "mute tv")
    });
    key(window, VK_TAB);
    on("tv level");
    key(window, VK_HOME);
    bar.until("silence", |s| value(s, "tv level") == 0.0);
    key(window, VK_RIGHT);
    bar.until("one more", |s| {
        value(s, "tv level") == 1.0 && value(s, "tv mute") == false
    });

    works_for_a_screen_reader(&bar, window);

    // Other looks are taken over while it's open.
    bar.set("volume.wave", "true");
    bar.set("theme.preset", "rose-pine");
    bar.until("the theme", |s| s["flyout"]["theme"] == "rose-pine");
    assert!(!bar.log().contains("failed"), "{}", bar.log());
}

fn automation() -> IUIAutomation {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) });
    unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL) }.unwrap()
}

/// Reads and uses it the way Narrator and NVDA do.
fn works_for_a_screen_reader(bar: &Running, window: HWND) {
    // A thread of its own, as the tests' own may have been set up otherwise.
    let window = window.0 as isize;
    let used = std::thread::spawn(move || unsafe {
        let automation = automation();
        let root = automation
            .ElementFromHandle(HWND(window as *mut _))
            .unwrap();
        let every = automation.CreateTrueCondition().unwrap();
        let all = root.FindAll(TreeScope_Children, &every).unwrap();
        let all: Vec<_> = (0..all.Length().unwrap())
            .map(|index| all.GetElement(index).unwrap())
            .collect();
        let told: Vec<_> = all
            .iter()
            .map(|element| {
                let rect = element.CurrentBoundingRectangle().unwrap();
                (
                    element.CurrentName().unwrap().to_string(),
                    element.CurrentControlType().unwrap(),
                    rect.right > rect.left && rect.bottom > rect.top,
                )
            })
            .collect();
        let of = |kind| {
            let ours = |name: &str| name.contains("Speakers");
            let at = told
                .iter()
                .position(|(name, other, _)| *other == kind && ours(name));
            all[at.unwrap_or_else(|| panic!("{told:?}"))].clone()
        };
        let slider = of(UIA_SliderControlTypeId);
        let range: IUIAutomationRangeValuePattern = slider
            .GetCurrentPattern(UIA_RangeValuePatternId)
            .unwrap()
            .cast()
            .unwrap();
        let words: IUIAutomationValuePattern = slider
            .GetCurrentPattern(UIA_ValuePatternId)
            .unwrap()
            .cast()
            .unwrap();
        let limits = (
            range.CurrentValue().unwrap(),
            range.CurrentMaximum().unwrap(),
            words.CurrentValue().unwrap().to_string(),
        );
        range.SetValue(37.0).unwrap();
        let button = of(UIA_ButtonControlTypeId);
        let toggle: IUIAutomationTogglePattern = button
            .GetCurrentPattern(UIA_TogglePatternId)
            .unwrap()
            .cast()
            .unwrap();
        let state = toggle.CurrentToggleState().unwrap();
        toggle.Toggle().unwrap();
        let choice: IUIAutomationSelectionItemPattern = of(UIA_RadioButtonControlTypeId)
            .GetCurrentPattern(UIA_SelectionItemPatternId)
            .unwrap()
            .cast()
            .unwrap();
        assert!(!choice.CurrentIsSelected().unwrap().as_bool());
        choice.Select().unwrap();
        // Last, as using something moves the focus there too.
        slider.SetFocus().unwrap();
        (
            root.CurrentName().unwrap().to_string(),
            told,
            limits,
            state == ToggleState_On,
        )
    });
    let (title, told, limits, state) = used.join().unwrap();
    assert_eq!(title, "Volume and devices");
    assert!(
        told.iter()
            .all(|(name, _, there)| !name.is_empty() && *there),
        "{told:?}"
    );
    assert_eq!(limits, (95.0, 100.0, "95%".into()));
    bar.until("what was asked for", |s| {
        part(&s["flyout"], "desk level")["value"] == 37.0
            && part(&s["flyout"], "desk mute")["value"] == !state
            && part(&s["flyout"], "desk use")["value"] == true
            && s["flyout"]["focus"] == "desk level"
    });
}

/// The middle button mutes and opens nothing, and a key opens it too.
#[test]
fn the_volume_mutes_with_the_other_button() {
    let _alone = alone();
    let bar = bar(&[]);
    let x = bar.middle(Some("volume")).0 - numbers(&bar.status()["window"])[0];
    let muted = |count| {
        bar.until("it muted", |s| {
            s["pretended"] == json!(vec!["keys.mute"; count])
        });
    };
    post(bar.input(), WM_MBUTTONDOWN, 0, (x, 20));
    muted(1);
    assert!(bar.status()["flyout"].is_null());
    click_section(&bar, "volume");
    let status = bar.until("the flyout", |s| !s["flyout"].is_null());
    muted(1);
    // The key closes it again, and by key it opens with the focus shown.
    assert_eq!(status["flyout"]["keyed"], false);
    let key = || post(bar.main(), WM_HOTKEY, 10, (0, 0));
    key();
    closed(&bar, handle(&status["flyout"]["handle"]));
    key();
    bar.until("the focus", |s| s["flyout"]["keyed"] == true);
}

/// As many devices as on the owner's PC, on a pretended monitor of 1920 by 1080 with two kinds of scaling.
#[test]
fn a_long_list_folds_and_scrolls_on_a_small_monitor() {
    let _alone = alone();
    let (_, all) = monitor();
    let list = std::env::temp_dir().join(format!("quartz-flyouts-{}.json", std::process::id()));
    let set = |scale: f32| {
        let rect = [
            all.left,
            all.top,
            (all.left + 1920).min(all.right),
            (all.top + 1080).min(all.bottom),
        ];
        let screen = json!([{"name": "A", "rect": rect, "scale": scale, "primary": true}]);
        std::fs::write(&list, screen.to_string()).unwrap();
        rect
    };
    let screen = set(1.5);
    let device = |n: u32| {
        json!({"id": n.to_string(), "name": format!("Device {n}"), "about": "Card", "percent": n * 5,
            "input": n >= 10, "default": n == 0 || n == 10})
    };
    let devices = json!((0..17).map(device).collect::<Vec<_>>()).to_string();
    let bar = bar(&[
        ("QUARTZ_DEVICES", &devices),
        ("QUARTZ_SCREENS", list.to_str().unwrap()),
        ("QUARTZ_MONITOR", ""),
    ]);
    let inside = |flyout: &Value| {
        let [x, y, width, height] = numbers(&flyout["place"]);
        let fits =
            x >= screen[0] && y >= screen[1] && x + width <= screen[2] && y + height <= screen[3];
        assert!(fits, "{:?} isn't in {screen:?}", [x, y, width, height]);
        height
    };
    for scale in [1.5, 1.0] {
        set(scale);
        post(bar.main(), WM_DISPLAYCHANGE, 0, (0, 0));
        bar.until("the scaling", |s| s["scale"] == json!(scale));
        bar.settled();
        let folded = open(&bar, "volume");
        let height = inside(&folded);
        println!(
            "folded at {scale}: {height}, scrolls: {}",
            folded["scrolls"]
        );
        assert_eq!(folded["scrolls"], false, "folded, it fits either way");
        let window = handle(&folded["handle"]);
        for (list, count) in [("Output fold", 14), ("Input fold", 17)] {
            let id = part(&folded, list)["id"].clone();
            loop {
                let status = bar.status();
                if status["flyout"]["focus"] == id && status["flyout"]["keyed"] == true {
                    break;
                }
                key(window, VK_TAB);
                std::thread::sleep(Duration::from_millis(15));
            }
            key(window, VK_RETURN);
            bar.until("all of them", |s| {
                let parts = s["flyout"]["parts"].as_array().unwrap();
                let marks = parts
                    .iter()
                    .filter(|p| p["id"].as_str().unwrap().ends_with(" use"));
                marks.count() == count
            });
        }
        let whole = bar.status()["flyout"].clone();
        let height = inside(&whole);
        println!(
            "in full at {scale}: {height}, scrolls: {}",
            whole["scrolls"]
        );
        assert_eq!(whole["scrolls"], scale == 1.5);
        // The keyboard brings the last one into view, and the first one back.
        let seen = |s: &Value| {
            let on = part(&s["flyout"], s["flyout"]["focus"].as_str().unwrap());
            let [_, y, _, height] = numbers(&on["place"]);
            let [_, top, _, tall] = numbers(&s["flyout"]["place"]);
            y >= top && y + height <= top + tall
        };
        bar.until("the last one", |s| {
            s["flyout"]["focus"] == "Input fold" && seen(s)
        });
        key(window, VK_TAB);
        bar.until("the first one", |s| {
            s["flyout"]["focus"] == "0 use" && s["flyout"]["scroll"] == 0.0
        });
        key(window, VK_ESCAPE);
        closed(&bar, window);
    }
    _ = std::fs::remove_file(list);
}

/// Two players, neither of them real.
#[test]
fn the_player_opens_from_its_title_and_does_what_is_asked() {
    let _alone = alone();
    let players = json!([
        {"app": "One.exe", "title": "First song", "artist": "Someone", "album": "Album", "position": 60, "end": 200},
        {"app": "Two.exe", "title": "Second song", "position": 10, "end": 100, "paused": true, "previous": false}
    ]);
    let bar = bar(&[("QUARTZ_PLAYING", &players.to_string())]);
    let title = || {
        // The right end of the section is the title in the style that's on by default.
        let status = bar.settled();
        let items = status["items"].as_array().unwrap();
        let media = items.iter().find(|item| item["item"] == "media").unwrap();
        let width = media["width"].as_f64().unwrap() / 2.0;
        let (x, _) = bar.middle(Some("media"));
        (x - numbers(&status["window"])[0] + width as i32 - 30, 20)
    };
    let (x, y) = title();
    let done = |what: &[&str]| {
        bar.until("it was done", |s| s["pretended"] == json!(what));
    };
    post(bar.input(), WM_MOUSEMOVE, 0, (x, y));
    post(bar.input(), WM_MBUTTONDOWN, 0, (x, y));
    done(&["keys.playPause"]);
    click_at(bar.input(), x, y);
    let flyout = bar.until("the player", |s| s["flyout"]["kind"] == "Player")["flyout"].clone();
    let window = handle(&flyout["handle"]);
    let value = |s: &Value, name: &str| part(&s["flyout"], name)["value"].clone();
    assert_eq!(
        part(&flyout, "One.exe title")["name"],
        "First song, Someone, Album"
    );
    assert_eq!(part(&flyout, "One.exe show")["value"], true);
    let parts = flyout["parts"].as_array().unwrap();
    assert!(parts.iter().all(|part| part["id"] != "Two.exe previous"));

    // One goes on by itself, and the other stands still.
    let start = value(&bar.status(), "One.exe position").as_f64().unwrap();
    let status = bar.until("a second", |s| {
        value(s, "One.exe position").as_f64().unwrap() > start + 0.9
    });
    assert_eq!(value(&status, "Two.exe position"), 10.0);

    // Dragging shows where it would go, and only letting go sends it there.
    let (x, y) = at(&flyout, "Two.exe position");
    post(window, WM_LBUTTONDOWN, 1, (x - 60, y));
    post(window, WM_MOUSEMOVE, 1, (x, y));
    let status = bar.until("the middle", |s| value(s, "Two.exe position") == 50.0);
    assert_eq!(status["pretended"], json!(["keys.playPause"]));
    post(window, WM_LBUTTONUP, 0, (x, y));
    done(&["keys.playPause", "seek Two.exe 50"]);
    key(window, VK_RIGHT);
    let all = ["keys.playPause", "seek Two.exe 50", "seek Two.exe 55"];
    done(&all);
    assert_eq!(value(&bar.status(), "Two.exe position"), 55.0);

    for (name, what) in [
        ("play", "play Two.exe"),
        ("next", "next Two.exe"),
        ("show", "show Two.exe"),
    ] {
        let (x, y) = at(&flyout, &format!("Two.exe {name}"));
        click_at(window, x, y);
        bar.until(what, |s| {
            s["pretended"].as_array().unwrap().last().unwrap() == what
        });
    }
    bar.until("the other one on the bar", |s| {
        s["media"]["title"] == "Second song"
            && value(s, "Two.exe show") == true
            && value(s, "One.exe show") == false
            && part(&s["flyout"], "Two.exe play")["name"] == "Pause: Second song"
    });
    // Every look it can have goes on from the last.
    for art in ["off", "small", "large"] {
        bar.set("media.albumArt", art);
    }
    for progress in ["bars", "wave"] {
        bar.set("media.progress", progress);
        std::thread::sleep(Duration::from_millis(700));
        bar.picture(progress);
    }
    key(window, VK_ESCAPE);
    closed(&bar, window);

    // By key.
    let last = |s: &Value| s["pretended"].as_array().unwrap().last().unwrap() == "keys.playPause";
    post(bar.main(), WM_HOTKEY, 11, (0, 0));
    bar.until("the player", |s| s["flyout"]["kind"] == "Player");
    post(bar.main(), WM_HOTKEY, 11, (0, 0));
    bar.until("it closed", |s| s["flyout"].is_null());

    // On a button of the section the middle one pauses too, and doesn't press it.
    bar.set("media.style", "pill");
    let status = bar.settled();
    let next: Vec<f64> = serde_json::from_value(status["controls"][2].clone()).unwrap();
    let items = status["items"].as_array().unwrap();
    let media = items.iter().find(|item| item["item"] == "media").unwrap();
    let groups = status["groups"].as_array().unwrap();
    let island = groups.iter().position(|group| *group == media["island"]);
    let island = numbers(&status["islands"][island.unwrap()])[0];
    let next = island - numbers(&status["window"])[0]
        + (media["x"].as_f64().unwrap() + next[0] + next[1] / 2.0) as i32;
    let before = status["pretended"].as_array().unwrap().len();
    post(bar.input(), WM_MBUTTONDOWN, 0, (next, 20));
    let status = bar.until("it was done", |s| {
        s["pretended"].as_array().unwrap().len() > before
    });
    assert!(last(&status), "{}", status["pretended"]);
    assert!(!bar.log().contains("failed"), "{}", bar.log());
}

/// What's in the file counts, also when it's again what it was before the bar wrote something else.
#[test]
fn the_file_put_back_at_once_is_seen() {
    let _alone = alone();
    let bar = bar(&[]);
    let file = bar.home.join("config.json");
    bar.set("network.units", "bits");
    bar.until("it saved", |s| s["saved"] == true);
    std::thread::sleep(Duration::from_millis(300));
    let bits = std::fs::read_to_string(&file).unwrap();
    let x = bar.middle(Some("network")).0 - numbers(&bar.status()["window"])[0];
    let _flyout = open(&bar, "network");
    let scale = |wanted: &str| {
        bar.until(wanted, |s| {
            part(&s["flyout"], "net scale")["name"]
                .as_str()
                .unwrap()
                .ends_with(wanted)
        });
    };
    scale("b/s");
    for _ in 0..3 {
        post(bar.input(), WM_MBUTTONDOWN, 0, (x, 20));
        let start = Instant::now();
        while std::fs::read_to_string(&file).is_ok_and(|text| text == bits) {
            assert!(start.elapsed() < Duration::from_secs(5), "it never wrote");
        }
        std::fs::write(&file, &bits).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        scale("b/s");
    }
}

/// A new reading moves the graph on, evenly or at once as animations are set, and never makes it brighter meanwhile.
#[test]
fn a_graph_glides_and_never_blinks() {
    let _alone = alone();
    let file = std::env::temp_dir().join(format!("quartz-graph-{}", std::process::id()));
    // Low, and from this reading on high.
    let give = |step: usize| {
        let history: Vec<_> = (0..61)
            .map(|at| [0.0, if at < step { 20.0 } else { 80.0 }])
            .collect();
        let pc = json!({"processor": 0, "memory": [80, 100], "history": history});
        let new = file.with_extension("new");
        std::fs::write(&new, pc.to_string()).unwrap();
        // It may be being read just then.
        while std::fs::rename(&new, &file).is_err() {
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    give(40);
    let bar = bar(&[("QUARTZ_SYSTEM", file.to_str().unwrap())]);
    bar.set("skin", "solid");
    let mut step = 40;
    for (how, animations) in [("glides", "interactive"), ("jumps", "none")] {
        bar.set("performance.animations", animations);
        bar.settled();
        let flyout = open(&bar, "memory");
        std::thread::sleep(Duration::from_millis(900));
        let [x, y, width, height] = numbers(&part(&flyout, "memory graph")["place"]);
        // Halfway up between the two, where only the high part is filled.
        let line = RECT {
            left: x,
            top: y + height / 2,
            right: x + width,
            bottom: y + height / 2 + 1,
        };
        let grey =
            |pixel: &[u8; 4]| i32::from(pixel[0]) + i32::from(pixel[1]) + i32::from(pixel[2]);
        let (mut fill, mut edges, mut most) = (0, Vec::new(), 0);
        for _ in 0..3 {
            step -= 1;
            give(step);
            let start = Instant::now();
            pointer::scan(line, |_, pixels| {
                // Far from the edge, and from the end of the line.
                let there = grey(&pixels[pixels.len() * 9 / 10]);
                if fill == 0 {
                    fill = there;
                }
                most = most.max((there - fill).abs());
                let ground = grey(&pixels[pixels.len() / 10]);
                let half = (fill - ground).abs() / 2;
                let edge = pixels.iter().position(|p| (grey(p) - ground).abs() > half);
                edges.extend(edge);
                start.elapsed() < Duration::from_millis(1000)
            });
        }
        println!("{how}: brightness off by {most}, edge at {edges:?}");
        assert!(most <= 3, "{how}: it blinks by {most} of {fill}");
        assert!(
            edges.windows(2).all(|two| two[1] <= two[0]),
            "{how}: {edges:?}"
        );
        let went = edges[0] - edges[edges.len() - 1];
        assert!(went >= 6, "{how}: it went on by {went}");
        edges.dedup();
        // Three readings, each at once or by way of what's between.
        assert_eq!(edges.len() > 4, how == "glides", "{how}: {edges:?}");
        bar.picture(how);
        click_section(&bar, "memory");
        bar.until("it closed", |s| s["flyout"].is_null());
    }
    assert!(!bar.log().contains("failed"), "{}", bar.log());
    _ = std::fs::remove_file(&file);
}

/// The date is a stand-in from a file, which midnight is played with. The names are Windows'.
#[test]
fn the_calendar_opens_from_the_clock_and_turns_every_way_there_is() {
    let _alone = alone();
    let file = std::env::temp_dir().join(format!("quartz-today-{}", std::process::id()));
    std::fs::write(&file, "2026-12-31").unwrap();
    let bar = bar(&[
        ("QUARTZ_TODAY", file.to_str().unwrap()),
        ("QUARTZ_PLAYING", SONG),
    ]);
    bar.set("clock.firstDay", "monday");
    let flyout = open(&bar, "clock");
    assert_eq!(flyout["kind"], "Home");
    let window = handle(&flyout["handle"]);
    let text = |s: &Value, id: &str| part(&s["flyout"], id)["text"].as_str().unwrap().to_owned();
    let row = |s: &Value, week: usize| {
        let days = (0..7).map(|at| text(s, &format!("day {}", 7 * week + at)));
        days.collect::<Vec<_>>().join(" ")
    };
    let weeks = |s: &Value| {
        let all = (0..6).map(|week| text(s, &format!("week {week}")));
        all.collect::<Vec<_>>().join(" ")
    };
    let today = |s: &Value| {
        let parts = s["flyout"]["parts"].as_array().unwrap();
        let found = parts
            .iter()
            .find(|p| p["name"].as_str().unwrap().ends_with(", today"));
        found.map(|p| p["text"].as_str().unwrap().to_owned())
    };
    // The month, once its first week is this one.
    let month = |what: &str, first: &str| bar.until(what, |s| row(s, 0) == first);
    let december = "30 1 2 3 4 5 6";
    let status = month("December", december);
    assert_eq!(weeks(&status), "49 50 51 52 53 1");
    assert_eq!(today(&status).as_deref(), Some("31"));
    assert!(text(&status, "title").contains("2026"));
    // Both skins, dark and light.
    for (case, skin, theme) in [
        ("neosoft-dark", "solid", "nord"),
        ("neosoft-light", "solid", "catppuccin-latte"),
        ("glass-dark", "glass", "nord"),
        ("glass-light", "glass", "rose-pine-dawn"),
    ] {
        bar.set("skin", skin);
        bar.set("theme.preset", theme);
        bar.until(case, |s| s["flyout"]["theme"] == theme);
        bar.picture(case);
    }

    // Its buttons, and the way back.
    let click = |name: &str| {
        let (x, y) = at(&bar.status()["flyout"], name);
        click_at(window, x, y);
    };
    let (x, y) = at(&bar.status()["flyout"], "Next month");
    // Someone's real mouse can go over it meanwhile, here and before the wheel.
    let mut turns = 0;
    while bar.status()["tip"] != "Next month" {
        turns += 1;
        assert!(turns < 50, "never saw its tip");
        post(window, WM_MOUSEMOVE, 0, (x + turns % 2, y));
        std::thread::sleep(Duration::from_millis(100));
    }
    click("Next month");
    let status = month("January", "28 29 30 31 1 2 3");
    assert_eq!(weeks(&status), "53 1 2 3 4 5");
    assert_eq!(text(&status, "date"), "Back to today");
    click("Previous month");
    month("December again", december);
    click("Previous month");
    month("November", "26 27 28 29 30 31 1");
    click("today");
    month("today", december);

    // The wheel, up for what was before.
    let wheel = |delta: i32| {
        post(window, WM_MOUSEMOVE, 0, (x, y));
        post(
            window,
            WM_MOUSEWHEEL,
            usize::from(delta as u16) << 16,
            (0, 0),
        );
    };
    wheel(120);
    month("a step back", "26 27 28 29 30 31 1");
    wheel(-240);
    month("two on", "28 29 30 31 1 2 3");

    // The keyboard: a month, a year, today, and Tab to a button.
    key(window, VK_HOME);
    month("home", december);
    key(window, VK_RIGHT);
    month("right", "28 29 30 31 1 2 3");
    key(window, VK_PRIOR);
    month("page up", december);
    key(window, VK_DOWN);
    let status = month("a year on", "29 30 1 2 3 4 5");
    assert!(text(&status, "title").contains("2027"));
    key(window, VK_UP);
    month("a year back", december);
    for _ in 0..3 {
        key(window, VK_TAB);
    }
    bar.until("the button", |s| s["flyout"]["focus"] == "next");
    key(window, VK_RETURN);
    month("by Enter", "28 29 30 31 1 2 3");
    key(window, VK_HOME);
    month("and back", december);

    // Its own settings, live.
    bar.set("clock.firstDay", "sunday");
    month("from Sunday", "29 30 1 2 3 4 5");
    bar.set("clock.weekNumbers", "false");
    bar.until("no numbers", |s| {
        let parts = s["flyout"]["parts"].as_array().unwrap();
        parts
            .iter()
            .all(|p| !p["id"].as_str().unwrap().starts_with("week "))
    });
    bar.set("clock.weekNumbers", "true");
    bar.set("clock.firstDay", "monday");
    month("from Monday", december);

    // Midnight passes while it's open, into another year. Windows says so when the clock is set.
    std::fs::write(&file, "2027-01-01").unwrap();
    post(bar.main(), WM_TIMECHANGE, 0, (0, 0));
    let status = month("the new year", "28 29 30 31 1 2 3");
    assert_eq!(today(&status).as_deref(), Some("1"));
    assert_ne!(text(&status, "date"), "Back to today");
    bar.picture("midnight");

    key(window, VK_ESCAPE);
    closed(&bar, window);
    // By key, with the keyboard shown at once, and it starts from today again.
    post(bar.main(), WM_HOTKEY, 12, (0, 0));
    let status = bar.until("by key", |s| s["flyout"]["kind"] == "Home");
    assert_eq!(status["flyout"]["keyed"], true);
    post(bar.main(), WM_HOTKEY, 12, (0, 0));
    bar.until("it closed", |s| s["flyout"].is_null());
    assert_eq!(bar.status()["pretended"], json!([]));
    assert!(!bar.log().contains("failed"), "{}", bar.log());
    _ = std::fs::remove_file(file);
}

/// Takes the focus for about a second.
#[test]
fn it_takes_the_focus_and_gives_it_back() {
    let _alone = alone();
    let bar = bar(&[("QUARTZ_FLYOUTS", "focus")]);
    let front = || unsafe { GetForegroundWindow() };
    let before = front();
    let window = handle(&open(&bar, "volume")["handle"]);
    bar.soon("the focus", || front() == window);
    key(window, VK_ESCAPE);
    closed(&bar, window);
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(front(), before);
    assert!(!bar.log().contains("without the focus"), "{}", bar.log());
}

/// Made up, with addresses that are kept for examples.
#[test]
fn the_network_flyout_shows_stand_in_adapters() {
    let _alone = alone();
    let file = std::env::temp_dir().join(format!("quartz-network-{}", std::process::id()));
    let cable = json!({
        "name": "Cable", "kind": "wired", "main": true, "ipv4": ["192.0.2.10"], "gateway": ["192.0.2.1"],
        "dns": ["192.0.2.53", "198.51.100.53"], "link": [2_500_000_000u64, 2_500_000_000u64],
        "totals": [48_318_382_080u64, 3_221_225_472u64],
    });
    let vpn = json!({"name": "Some VPN", "kind": "vpn", "ipv4": ["198.51.100.7"]});
    let long = json!({
        "name": "A virtual adapter with a name that goes on for far longer than there is any room for",
        "ipv4": ["203.0.113.200"],
    });
    let give = |adapters: Value, history: Vec<[f64; 2]>| {
        let [down, up] = history.last().copied().unwrap_or_default();
        let new = file.with_extension("new");
        let all = json!({"adapters": adapters, "history": history, "down": down, "up": up});
        std::fs::write(&new, all.to_string()).unwrap();
        // It may be being read just then.
        while std::fs::rename(&new, &file).is_err() {
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    const MIB: f64 = 1048576.0;
    // Two downloads, the second still going, and some of it answered.
    let usual: Vec<[f64; 2]> = (0..61)
        .map(|at| {
            let at = f64::from(at);
            let hill = |middle: f64, wide: f64| (-((at - middle) / wide).powi(2)).exp();
            let ripple = 1.0 + 0.25 * (at * 1.7).sin();
            let down = (40.0 * hill(14.0, 6.0) + 12.0 * hill(58.0, 12.0)) * ripple * MIB;
            [down + 20e3, 0.06 * down + 3.0 * MIB * hill(35.0, 4.0) + 8e3]
        })
        .collect();
    give(json!([cable, vpn]), usual.clone());
    let bar = bar(&[("QUARTZ_NETWORK", file.to_str().unwrap())]);
    let flyout = open(&bar, "network");
    assert_eq!(flyout["kind"], "Network");
    let window = handle(&flyout["handle"]);
    let text = |s: &Value, id: &str| {
        let parts = s["flyout"]["parts"].as_array();
        let part = parts.and_then(|parts| parts.iter().find(|part| part["id"] == id));
        part.map(|part| part["name"].as_str().unwrap().to_owned())
    };
    let shows = |what: &str, id: &str, wanted: &str| {
        bar.until(what, |s| text(s, id).as_deref() == Some(wanted))
    };
    let status = shows("the scale", "net scale", "Scale to 50 MiB/s");
    for (id, wanted) in [
        ("main 0 value", "Type: Ethernet"),
        ("main 1 value", "IPv4: 192.0.2.10"),
        ("main 5 value", "Link speed: 2.5 Gbps / 2.5 Gbps"),
        ("main 6 value", "Received: 45.0 GiB"),
        ("other 0 value", "Some VPN: 198.51.100.7"),
    ] {
        assert_eq!(text(&status, id).as_deref(), Some(wanted));
    }
    for (case, skin, theme) in [
        ("neosoft-dark", "solid", "nord"),
        ("neosoft-light", "solid", "catppuccin-latte"),
        ("glass-dark", "glass", "nord"),
        ("glass-light", "glass", "rose-pine-dawn"),
    ] {
        bar.set("skin", skin);
        bar.set("theme.preset", theme);
        bar.until(case, |s| s["flyout"]["theme"] == theme);
        bar.picture(case);
    }
    bar.set("skin", "solid");
    bar.set("theme.preset", "nord");

    // In bits, as the section is set.
    bar.set("network.units", "bits");
    shows("bits", "net scale", "Scale to 500 Mb/s");
    // The middle button on the section does the same.
    let status = bar.settled();
    let (x, _) = bar.middle(Some("network"));
    let x = x - numbers(&status["window"])[0];
    post(bar.input(), WM_MBUTTONDOWN, 0, (x, 20));
    shows("bytes", "net scale", "Scale to 50 MiB/s");

    // Nothing going on, and then a burst.
    give(json!([cable]), vec![[0.0, 0.0]; 61]);
    let status = shows("idle", "up", "↑ Upload: 0 B/s");
    assert_eq!(
        text(&status, "net scale").as_deref(),
        Some("Scale to 1 MiB/s")
    );
    assert_eq!(text(&status, "other 0 value"), None);
    bar.picture("idle");
    let mut burst = usual.clone();
    burst.splice(50.., [[3.0 * 1024.0 * MIB, 2.0 * MIB]; 11]);
    give(json!([cable]), burst);
    shows("a burst", "down", "↓ Download: 3.00 GiB/s");
    shows("its scale", "net scale", "Scale to 5 GiB/s");
    bar.picture("burst");

    // The adapter goes while it's open, and then all of them.
    give(json!([vpn, long]), vec![[0.0, 0.0]; 61]);
    let status = shows("gone", "nothing", "Not connected");
    assert_eq!(text(&status, "main 0 value"), None);
    bar.picture("not-connected");
    give(json!([]), Vec::new());
    bar.until("nothing left", |s| text(s, "other 0 value").is_none());

    // Several, more than fit: the keys scroll it, as there's nothing on it to go to.
    let many: Vec<Value> = (0..80)
        .map(|at| json!({"name": format!("Adapter {at}"), "ipv4": [format!("203.0.113.{at}")]}))
        .chain([cable.clone(), long.clone()])
        .collect();
    give(json!(many), usual);
    bar.until("all of them", |s| s["flyout"]["scrolls"] == true);
    let scrolled = |what: &str, wanted: fn(f64) -> bool| {
        bar.until(what, |s| wanted(s["flyout"]["scroll"].as_f64().unwrap()))
    };
    key(window, VK_DOWN);
    scrolled("a line down", |at| at == 40.0);
    key(window, VK_END);
    scrolled("the end", |at| at > 40.0);
    bar.picture("many");
    key(window, VK_HOME);
    scrolled("the top", |at| at == 0.0);

    key(window, VK_ESCAPE);
    closed(&bar, window);
    post(bar.main(), WM_HOTKEY, 13, (0, 0));
    bar.until("by key", |s| s["flyout"]["kind"] == "Network");
    post(bar.main(), WM_HOTKEY, 13, (0, 0));
    bar.until("it closed", |s| s["flyout"].is_null());
    bar.soon("nothing left behind", || bar.status()["leaving"] == 0);
    assert!(!bar.log().contains("failed"), "{}", bar.log());
    _ = std::fs::remove_file(file);
}

/// Made up: no program, drive or PC of this one is in it.
/// The sections whose flyout is being read for.
fn reading(status: &Value) -> Vec<&'static str> {
    let all = ["cpu", "memory", "disk", "battery"].into_iter();
    all.filter(|name| status[*name]["reading"] == true)
        .collect()
}

#[test]
fn the_system_flyout_shows_a_stand_in_pc() {
    let _alone = alone();
    const GIB: u64 = 1 << 30;
    let file = std::env::temp_dir().join(format!("quartz-system-{}", std::process::id()));
    let long = "A drive with a name that goes on for far longer than there is any room for";
    let drive = |letter: &str, name: &str, free: u64| json!({"letter": letter, "name": name, "free": free * GIB, "total": 1000 * GIB});
    let battery = json!({"charge": 64, "left": 9000, "health": 91, "cycles": 212});
    let history: Vec<[f64; 2]> = (0..60)
        .map(|at| {
            let at = f64::from(at);
            let hill = |middle: f64, wide: f64| (-((at - middle) / wide).powi(2)).exp();
            let ripple = 1.0 + 0.2 * (at * 1.7).sin();
            [
                (8.0 + 60.0 * hill(40.0, 9.0)) * ripple,
                48.0 + 14.0 * hill(52.0, 15.0),
            ]
        })
        // The graphs end at what is now.
        .chain([[23.0, 63.0]])
        .collect();
    let mut pc = json!({
        "processor": 23, "speed": 3500, "cores": 48, "threads": 96, "memory": [20 * GIB, 32 * GIB],
        "swap": [GIB, 8 * GIB], "history": history, "battery": battery,
        "name": "EXAMPLE-PC", "system": "Windows 11 Pro 24H2", "uptime": 273_600,
        "processes": [
            ["browser", 14, 12.4, 3 * GIB], ["editor", 1, 6.1, GIB], ["game", 1, 3.2, 2 * GIB],
            ["a program with a name far too long for the row it has on the flyout", 1, 0.8, GIB / 2],
            ["player", 2, 0.4, GIB / 4], ["tiny", 1, 0.0, 1024],
        ],
        "disks": [drive("C:", "System", 412), drive("D:", "Data", 38), {"letter": "E:", "name": "Stick"}],
    });
    let give = |pc: &Value| {
        let new = file.with_extension("new");
        std::fs::write(&new, pc.to_string()).unwrap();
        // It may be being read just then.
        while std::fs::rename(&new, &file).is_err() {
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    give(&pc);
    let bar = bar(&[("QUARTZ_SYSTEM", file.to_str().unwrap())]);
    bar.set("sections.disk", "true");
    bar.until("all of them", |s| {
        let items = s["items"].as_array().unwrap();
        ["cpu", "memory", "disk", "battery"]
            .iter()
            .all(|name| items.iter().any(|i| i["item"] == *name))
    });
    bar.settled();
    let (x, _) = bar.middle(Some("cpu"));
    post(
        bar.input(),
        WM_MOUSEMOVE,
        0,
        (x - numbers(&bar.status()["window"])[0], 20),
    );

    let text = |s: &Value, id: &str| {
        let parts = s["flyout"]["parts"].as_array();
        let part = parts.and_then(|parts| parts.iter().find(|part| part["id"] == id));
        part.map(|part| part["name"].as_str().unwrap().to_owned())
    };
    let shows = |what: &str, id: &str, wanted: &str| {
        bar.until(what, |s| text(s, id).as_deref() == Some(wanted))
    };
    let first = |s: &Value| {
        let parts = s["flyout"]["parts"].as_array().into_iter().flatten();
        let mut ids = parts.filter_map(|part| part["id"].as_str());
        ids.next().map(str::to_owned)
    };
    let all = [
        ("cpu use", "Usage: 23%"),
        ("cpu speed", "Base speed: 3.50 GHz"),
        ("cores 0 value", "Cores: 48 cores, 96 threads"),
        ("cpu top 0 value", "browser ×14: 12%"),
        ("pc 0 value", "Name: EXAMPLE-PC"),
        ("pc 2 value", "Uptime: 3 d 4 h"),
        ("memory use", "In use: 63%"),
        ("memory used", "Used: 20.0 GiB"),
        ("memory 1 value", "Swap: 1.00 GiB of 8.00 GiB"),
        ("memory top 0 value", "browser ×14: 3.00 GiB"),
        ("disk D: space", "D: Data: 38.0 GiB free of 1000 GiB"),
        ("disk E: space", "E: Stick: Not answering"),
        ("charge", "Charge: 64%"),
        ("time", "Time left: 2 h 30 min"),
    ];
    // Each has only its own, and a click on another one switches. Only what it shows is read.
    for (item, heading, own) in [
        ("cpu", "Processor", 0..6),
        ("memory", "Memory", 6..10),
        ("disk", "Disks", 10..12),
        ("battery", "Battery", 12..14),
    ] {
        click_section(&bar, item);
        let status = bar.until(heading, |s| {
            first(s).as_deref() == Some(heading) && text(s, all[own.start].0).is_some()
        });
        assert_eq!(status["flyout"]["kind"], heading);
        assert_eq!(reading(&status), [item]);
        for (at, (id, wanted)) in all.iter().enumerate() {
            let wanted = own.contains(&at).then_some(*wanted);
            assert_eq!(text(&status, id).as_deref(), wanted, "{id} of {item}");
        }
        bar.picture(item);
    }
    // A click on the one it's open from closes it.
    click_section(&bar, "battery");
    bar.until("it closed", |s| s["flyout"].is_null());

    open(&bar, "cpu");
    for (case, skin, theme) in [
        ("neosoft-dark", "solid", "nord"),
        ("neosoft-light", "solid", "catppuccin-latte"),
        ("glass-dark", "glass", "nord"),
        ("glass-light", "glass", "rose-pine-dawn"),
    ] {
        if std::env::var_os("TEST_PICTURES").is_some() {
            bar.set("skin", skin);
            bar.set("theme.preset", theme);
            bar.until(case, |s| s["flyout"]["theme"] == theme);
            bar.picture(case);
        }
    }

    // Plugged in, a drive goes, and many others come.
    click_section(&bar, "disk");
    bar.until("the disks", |s| s["flyout"]["kind"] == "Disks");
    pc["battery"] = json!({"charge": 90, "plugged": true, "fullIn": 1500});
    let many: Vec<Value> = (b'C'..=b'Z')
        .filter(|letter| *letter != b'D')
        .map(|letter| drive(&format!("{}:", letter as char), long, 500))
        .collect();
    pc["disks"] = json!(many);
    give(&pc);
    let status = shows(
        "the drives",
        "disk Z: space",
        &format!("Z: {long}: 500 GiB free of 1000 GiB"),
    );
    assert_eq!(text(&status, "disk D: space"), None);

    // Without any, and without the battery while its flyout is open.
    pc["disks"] = json!([]);
    give(&pc);
    let says = |what: &str| {
        bar.until(what, |s| {
            let parts = s["flyout"]["parts"].as_array().into_iter().flatten();
            parts.into_iter().any(|part| part["name"] == what)
        })
    };
    says("No disks");
    click_section(&bar, "battery");
    shows("charging", "time", "Full in: 25 min");
    pc["battery"] = Value::Null;
    pc["processes"] = json!([]);
    give(&pc);
    says("No battery");
    bar.until("off the bar", |s| {
        s["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| i["item"] != "battery")
    });
    bar.picture("no-battery");
    let window = handle(&bar.status()["flyout"]["handle"]);

    // By its key, which goes to the processor from another one.
    key(window, VK_ESCAPE);
    closed(&bar, window);
    // The processor is off the bar, and still on the flyout.
    bar.set("sections.cpu", "false");
    post(bar.main(), WM_HOTKEY, 14, (0, 0));
    bar.until("by key", |s| first(s).as_deref() == Some("Processor"));
    shows("its use", "cpu use", "Usage: 23%");
    post(bar.main(), WM_HOTKEY, 14, (0, 0));
    bar.until("it closed", |s| s["flyout"].is_null());
    open(&bar, "memory");
    post(bar.main(), WM_HOTKEY, 14, (0, 0));
    bar.until("the processor", |s| s["flyout"]["kind"] == "Processor");
    post(bar.main(), WM_HOTKEY, 14, (0, 0));
    bar.until("closed by key", |s| {
        s["flyout"].is_null() && reading(s).is_empty()
    });
    bar.soon("nothing left behind", || bar.status()["leaving"] == 0);
    assert!(!bar.log().contains("failed"), "{}", bar.log());
    _ = std::fs::remove_file(file);
}

/// Nothing happens to this PC: `QUARTZ_PRETEND` has it written down only, and `QUARTZ_HOME` alone would keep it from that too.
#[test]
fn the_power_flyout_asks_twice_and_waits() {
    let _alone = alone();
    let (_, all) = monitor();
    let half = (all.left + all.right) / 2;
    let list = std::env::temp_dir().join(format!("quartz-power-{}.json", std::process::id()));
    let screens = json!([
        {"name": "A", "rect": [all.left, all.top, half, all.bottom], "scale": 1.0, "primary": true},
        {"name": "B", "rect": [half, all.top, all.right, all.bottom], "scale": 1.0, "primary": false},
    ]);
    std::fs::write(&list, screens.to_string()).unwrap();
    let screens = [
        ("QUARTZ_MONITOR", ""),
        ("QUARTZ_SCREENS", list.to_str().unwrap()),
    ];
    let bar = bar(&screens);
    let status = bar.status();
    // On both, with only the button for the settings after it.
    for at in [0, 1] {
        let items = status["bars"][at]["items"].as_array().unwrap();
        assert_eq!(items[items.len() - 2]["item"], "power");
    }
    let click_bar = |at: usize| {
        let bar = &status["bars"][at];
        let mut items = bar["items"].as_array().unwrap().iter();
        let item = items.find(|item| item["item"] == "power").unwrap();
        let island = numbers(bar["islands"].as_array().unwrap().last().unwrap());
        let middle = (item["x"].as_f64().unwrap() + item["width"].as_f64().unwrap() / 2.0) as i32;
        let x = island[0] - numbers(&bar["window"])[0] + middle;
        click_at(handle(&bar["input"]), x, 20);
    };
    let opened = |what: &str| {
        let flyout = bar.until(what, |s| s["flyout"]["kind"] == "Power")["flyout"].clone();
        (handle(&flyout["handle"]), flyout)
    };
    let click = |id: &str| {
        let flyout = bar.status()["flyout"].clone();
        let (x, y) = at(&flyout, id);
        click_at(handle(&flyout["handle"]), x, y);
    };
    let pretended = |s: &Value| s["pretended"].as_array().unwrap().len();
    // Longer than a double click.
    let pause = || std::thread::sleep(Duration::from_millis(550));
    let looks = |what: &str| {
        for (case, skin, theme) in [
            ("neosoft-dark", "solid", "nord"),
            ("neosoft-light", "solid", "catppuccin-latte"),
            ("glass-dark", "glass", "nord"),
            ("glass-light", "glass", "rose-pine-dawn"),
        ] {
            if std::env::var_os("TEST_PICTURES").is_some() {
                bar.set("skin", skin);
                bar.set("theme.preset", theme);
                bar.until(case, |s| s["flyout"]["theme"] == theme && s["skin"] == skin);
                bar.picture(&format!("{what}-{case}"));
            }
        }
    };

    click_bar(1);
    let (window, flyout) = opened("it on the second bar");
    assert_eq!(flyout["monitor"], "B");
    looks("usual");

    // A double click is only the first one, and so is a key that's held down.
    click("use Restart");
    click("use Restart");
    bar.until("one click", |s| s["power"]["armed"] == "Restart");
    pause();
    for _ in 0..5 {
        let held = LPARAM(1 << 30);
        let enter = WPARAM(VK_RETURN.0.into());
        unsafe { PostMessageW(Some(window), WM_KEYDOWN, enter, held).unwrap() };
    }
    let status_now = bar.status();
    assert_eq!(status_now["power"]["armed"], "Restart");
    assert!(status_now["power"]["coming"].is_null());
    let again = part(&status_now["flyout"], "use Restart")["name"].clone();
    assert_eq!(again, "Restart. Click again to confirm");
    if std::env::var_os("TEST_PICTURES").is_some() {
        click("use Restart");
        bar.until("it waiting", |s| s["power"]["coming"] == "Restart");
        click("use Lock");
        bar.picture("armed");
        click("cancel");
        bar.until("it cancelled", |s| s["power"]["coming"].is_null());
        click("use Restart");
        pause();
    }
    key(window, VK_RETURN);
    let coming = bar.until("it waiting", |s| s["power"]["coming"] == "Restart");
    assert!((58..=60).contains(&coming["power"]["left"].as_i64().unwrap()));
    looks("coming");

    // It goes on without the flyout and the bar, however long others wait from now on.
    key(window, VK_ESCAPE);
    closed(&bar, window);
    bar.picture("bar");
    bar.set("power.delay", "2");
    assert!(bar.ask(&["hide"]).0);
    let left = bar.status()["power"]["left"].as_i64().unwrap();
    bar.until("a second less", |s| {
        s["power"]["left"]
            .as_i64()
            .is_some_and(|now| now < left && now > 2)
    });
    assert!(bar.ask(&["show"]).0);

    // The other bar knows of it, and has the way out.
    click_bar(0);
    let (_, flyout) = opened("it on the first bar");
    assert_eq!(flyout["monitor"], "A");
    click("cancel");
    let gone = bar.until("it cancelled", |s| s["power"]["coming"].is_null());
    assert!(gone["power"]["ring"].is_null() && pretended(&gone) == 0);

    // Once its time is there it's done, and only once.
    click("use Shut down");
    pause();
    click("use Shut down");
    bar.until("it waiting", |s| s["power"]["coming"] == "Shut down");
    let done = bar.until("it done", |s| pretended(s) > 0);
    assert_eq!(done["pretended"], json!(["power Shut down"]));
    let after = bar.until("it closed", |s| s["flyout"].is_null());
    assert!(after["power"]["coming"].is_null() && after["power"]["problem"].is_null());

    // With clicks going through there's no button, but still its key.
    assert!(bar.ask(&["click-through", "on"]).0);
    bar.until("no button", |s| {
        let mut items = s["items"].as_array().unwrap().iter();
        s["clickThrough"] == true && items.all(|item| item["item"] != "power")
    });
    post(bar.main(), WM_HOTKEY, 15, (0, 0));
    let (window, _) = opened("it by key");
    // Closed, it forgets the first click.
    click("use Lock");
    bar.until("one click", |s| s["power"]["armed"] == "Lock");
    post(bar.main(), WM_HOTKEY, 15, (0, 0));
    closed(&bar, window);
    let last = bar.status();
    assert!(last["power"]["armed"].is_null() && pretended(&last) == 1);
    bar.soon("nothing left behind", || bar.status()["leaving"] == 0);
    let log = bar.log();
    assert!(!log.contains("failed") && !log.contains("crashed"), "{log}");
    _ = std::fs::remove_file(&list);

    // The last one is only about the bar, which is really gone then.
    post(bar.main(), WM_HOTKEY, 15, (0, 0));
    opened("it once more");
    click("use Quit Quartz");
    bar.until("one click", |s| s["power"]["armed"] == "Quit Quartz");
    pause();
    click("use Quit Quartz");
    bar.soon("it gone", || !bar.ask(&["status"]).0);
}

/// The accounts are made up, in a folder that stands in for those of the programs.
#[test]
fn the_limits_flyout_shows_stand_in_accounts() {
    let _alone = alone();
    let home = std::env::temp_dir().join(format!("quartz-limits-{}", std::process::id()));
    let now = || std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    let give = |file: &str, text: String| {
        let path = home.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let codex = |used: u32, resets: u64, week: u32| {
        let window = |used, minutes, resets| json!({"used_percent": used, "window_minutes": minutes, "resets_at": resets});
        let limits = json!({"primary": window(used, 300, resets), "secondary": window(week, 10080, now() + 260_000)});
        // Always the newest.
        let line = json!({"timestamp": "2099-01-01T00:00:00Z", "type": "event_msg", "payload": {"type": "token_count", "rate_limits": limits}});
        give(
            "codex/sessions/2099/01/01/rollout-a.jsonl",
            format!("{line}\n"),
        );
    };
    std::fs::create_dir_all(home.join("claude")).unwrap();
    give("claude/settings.json", "{}".into());
    let bar = bar(&[("QUARTZ_LIMITS", home.to_str().unwrap())]);
    let there = |s: &Value| {
        s["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["item"] == "limits")
    };
    // On by default, and yet nothing takes up any room.
    assert!(!there(&bar.status()));
    let samples = json!([{"t": (now() - 1500) * 1000, "org": "x", "u": {"fh": 38, "sd": 61}}]);
    codex(93, now() + 5000, 40);
    give(
        "claude-data/a.claude_b/plan-usage-history.json",
        json!({"version": 2, "samples": samples}).to_string(),
    );
    let budget = json!({"name": "Budget", "windows": [{"label": "Tokens", "used": 120, "of": 200, "minutes": 43200, "resets_at": now() + 1_600_000}]});
    give("own.json", budget.to_string());
    bar.set("limits.file", home.join("own.json").to_str().unwrap());
    let status = bar.until("three rings", |s| {
        s["limits"]["rings"].as_array().unwrap().len() == 3 && there(s)
    });
    let low: Vec<_> = status["limits"]["rings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|ring| &ring["low"])
        .collect();
    assert_eq!(low, [false, true, false]);
    bar.settled();
    let (x, _) = bar.middle(Some("limits"));
    let pointer = |message| {
        post(
            bar.input(),
            message,
            0,
            (x - numbers(&bar.status()["window"])[0], 20),
        )
    };
    pointer(WM_MOUSEMOVE);
    pointer(WM_MOUSELEAVE);
    bar.picture("bar");
    // One ring for them all, of the limits that are soonest full again: 62, 7 and 40 left.
    bar.set("limits.ring", "average");
    bar.until("one ring", |s| {
        s["limits"]["rings"] == json!([{"name": "Average", "left": 36, "low": false}])
    });
    bar.picture("average");
    bar.set("limits.ring", "each");
    bar.until("each again", |s| {
        s["limits"]["rings"].as_array().unwrap().len() == 3
    });
    bar.settled();

    let count = |wanted: &str| {
        let (x, _) = bar.middle(Some("limits"));
        let x = x - numbers(&bar.status()["window"])[0];
        post(bar.input(), WM_MBUTTONDOWN, 0, (x, 20));
        let file = bar.home.join("config.json");
        let start = Instant::now();
        while !std::fs::read_to_string(&file).is_ok_and(|text| {
            serde_json::from_str(&text).is_ok_and(|all: Value| all["limits"]["count"] == wanted)
        }) {
            assert!(start.elapsed() < Duration::from_secs(5), "not {wanted}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    count("used");
    count("left");
    let window = handle(&open(&bar, "limits")["handle"]);
    let text = |s: &Value, id: &str| {
        let parts = s["flyout"]["parts"].as_array();
        let part = parts.and_then(|parts| parts.iter().find(|part| part["id"] == id));
        part.map(|part| part["name"].as_str().unwrap().to_owned())
    };
    let status = bar.status();
    for (id, wanted) in [
        ("Claude 5 hours number", "5 hours: 62% left"),
        ("Claude 5 hours age", "Read 25 min ago"),
        ("Claude Week reset", "When it starts over isn't said"),
        ("Codex 5 hours number", "5 hours: 7% left"),
        ("Budget Tokens number", "Tokens: 40% left"),
    ] {
        assert_eq!(text(&status, id).as_deref(), Some(wanted), "{id}");
    }
    assert!(
        text(&status, "Codex 5 hours reset")
            .unwrap()
            .starts_with("Starts over ")
    );
    for (case, skin, theme) in [
        ("neosoft-dark", "solid", "nord"),
        ("neosoft-light", "solid", "catppuccin-latte"),
        ("glass-dark", "glass", "nord"),
        ("glass-light", "glass", "rose-pine-dawn"),
    ] {
        if std::env::var_os("TEST_PICTURES").is_some() {
            bar.set("skin", skin);
            bar.set("theme.preset", theme);
            bar.until(case, |s| s["flyout"]["theme"] == theme);
            bar.picture(case);
        }
    }

    // What starts over while it's open is full again without anyone saying so.
    bar.set("limits.count", "used");
    codex(95, now() + 5, 40);
    let number = |what: &str, wanted: &str| {
        bar.until(what, |s| {
            text(s, "Codex 5 hours number").as_deref() == Some(wanted)
        })
    };
    number("the new one", "5 hours: 95% used");
    let status = number("it start over", "5 hours: 0% used");
    assert!(
        text(&status, "Codex 5 hours reset")
            .unwrap()
            .ends_with("not read since")
    );
    assert_eq!(
        status["limits"]["rings"][1],
        json!({"name": "Codex", "left": 100, "low": false})
    );
    key(window, VK_ESCAPE);
    closed(&bar, window);

    // Claude Code's status line, by the button in the settings.
    let settings = home.join("claude/settings.json");
    let written = |what: &str, there: bool| {
        bar.soon(what, || {
            std::fs::read_to_string(&settings)
                .unwrap()
                .contains("statusline")
                == there
        });
    };
    assert!(bar.ask(&["settings"]).0);
    bar.until("the settings", |s| !s["settings"].is_null());
    bar.click("page sections");
    bar.until("sections", |s| s["settings"]["page"] == "sections");
    bar.click("arrangement=limits");
    bar.until("its part", |s| {
        !s["settings"]["places"]["Claude Code"].is_null()
    });
    bar.click("Claude Code");
    written("it connected", true);
    bar.until("the button saying so", |s| {
        s["limits"]["claudeCode"] == true
    });
    bar.click("Claude Code");
    written("it disconnected", false);
    unsafe { PostMessageW(Some(bar.settings()), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap() };

    // Off, it's gone, and its key still opens it.
    bar.set("sections.limits", "false");
    bar.until("it off", |s| !there(s) && s["limits"]["looking"] == false);
    for shown in [true, false] {
        post(bar.main(), WM_HOTKEY, 16, (0, 0));
        bar.until("it by key", |s| {
            text(s, "Budget Tokens number").is_some() == shown
        });
    }
    bar.soon("nothing left behind", || bar.status()["leaving"] == 0);
    assert!(!bar.log().contains("failed"), "{}", bar.log());
    _ = std::fs::remove_dir_all(home);
}

#[test]
fn the_calendar_shows_the_events_of_a_file() {
    let _alone = alone();
    let file = std::env::temp_dir().join(format!("quartz-events-{}.ics", std::process::id()));
    let event = |start: &str, title: &str| {
        format!("BEGIN:VEVENT\nDTSTART{start}\nSUMMARY:{title}\nEND:VEVENT\n")
    };
    let calendar = |events: &[(&str, &str)]| {
        let events = events.iter().map(|(start, title)| event(start, title));
        let events = events.collect::<String>();
        std::fs::write(&file, format!("BEGIN:VCALENDAR\n{events}END:VCALENDAR\n")).unwrap();
    };
    calendar(&[
        (":20261228T093000", "Dentist"),
        (";VALUE=DATE:20261228", "Ana's birthday"),
        (
            ":20261201T180000\nRRULE:FREQ=WEEKLY;BYDAY=TU,TH",
            "Volleyball with everyone from the old team\\, and dinner after",
        ),
    ]);
    let bar = bar(&[("QUARTZ_TODAY", "2026-12-28"), ("QUARTZ_PLAYING", SONG)]);
    bar.set("clock.firstDay", "monday");
    let flyout = open(&bar, "clock");
    let window = handle(&flyout["handle"]);
    let names = |s: &Value, of: &str| {
        let parts = s["flyout"]["parts"].as_array().unwrap().iter();
        let parts = parts.filter(|p| p["id"].as_str().unwrap().starts_with(of));
        parts
            .map(|p| p["name"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert!(
        !names(&bar.status(), "on ")
            .iter()
            .any(|name| name.contains(" event"))
    );
    // Chosen while it's open.
    bar.set("clock.calendars", file.to_str().unwrap());
    let status = bar.until("today's events", |s| names(s, "event ").len() == 3);
    let today = names(&status, "event ");
    assert_eq!(today[0], "All day Ana's birthday");
    assert!(
        today[1].contains("9:30") && today[1].ends_with("Dentist"),
        "{today:?}"
    );
    assert!(today[2].contains("Volleyball"), "tomorrow's: {today:?}");
    // Today, and every Tuesday and Thursday from the 1st to January 10th.
    let busy = names(&status, "on ");
    assert_eq!(
        busy.iter().filter(|name| name.contains("event")).count(),
        13
    );
    for (case, skin, theme) in [
        ("neosoft-dark", "solid", "nord"),
        ("glass-light", "glass", "rose-pine-dawn"),
    ] {
        bar.set("skin", skin);
        bar.set("theme.preset", theme);
        bar.until(case, |s| s["flyout"]["theme"] == theme);
        bar.picture(case);
    }
    let day = names(&status, "on ")
        .into_iter()
        .find(|name| name.contains("31"));
    let (x, y) = at(&bar.status()["flyout"], &day.unwrap());
    click_at(window, x, y);
    bar.until("another day", |s| {
        names(s, "event ")
            .first()
            .is_some_and(|name| name.contains("Volleyball"))
    });
    bar.picture("another-day");
    // It follows the file, and says when it can't.
    calendar(&[(":20261231T200000", "Fireworks")]);
    bar.until("the new file", |s| {
        names(s, "event ")
            .first()
            .is_some_and(|name| name.ends_with("Fireworks"))
    });
    std::fs::remove_file(&file).unwrap();
    bar.until("what's wrong", |s| {
        let names = names(s, "event ");
        names.len() == 2 && names[1].ends_with("there's no such file")
    });
    bar.picture("no-file");
    bar.set("clock.calendars", "");
    bar.until("only days", |s| {
        !names(s, "on ").iter().any(|name| name.contains(" event"))
    });
}

/// An event is made for a day and a time, comes back every week, and all of those are changed and deleted as one.
#[test]
fn the_calendar_takes_events_of_ones_own() {
    let _alone = alone();
    let bar = bar(&[("QUARTZ_TODAY", "2026-12-28"), ("QUARTZ_PLAYING", SONG)]);
    bar.set("clock.firstDay", "monday");
    let flyout = open(&bar, "clock");
    let window = handle(&flyout["handle"]);
    let parts = |s: &Value, of: &str| {
        let parts = s["flyout"]["parts"].as_array();
        let parts = parts.into_iter().flatten();
        parts
            .filter(|p| p["id"].as_str().unwrap().starts_with(of))
            .map(|p| p["name"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let click = |name: &str| {
        let status = bar.until(name, |s| {
            let parts = s["flyout"]["parts"].as_array();
            parts.is_some_and(|parts| parts.iter().any(|p| p["id"] == name))
        });
        let (x, y) = at(&status["flyout"], name);
        click_at(window, x, y);
    };
    let typed = |text: &str| {
        for unit in text.encode_utf16() {
            post(window, WM_CHAR, unit.into(), (0, 0));
        }
    };
    // What the days say they have, all of them together. Each has a dot.
    let dots = |s: &Value| {
        let days = parts(s, "on ").into_iter();
        days.filter_map(|name| {
            let count = name.split(" event").next()?.rsplit(", ").next()?;
            count
                .parse::<usize>()
                .ok()
                .filter(|_| name.contains(" event"))
        })
        .sum::<usize>()
    };
    let make = |title: &str, time: &str, color: u8| {
        click("add event");
        click("event title");
        typed(title);
        click("event time");
        typed(time);
        click("event repeat 1");
        // The days of the week come, and what's under them moves down.
        bar.until("the days", |s| {
            let parts = s["flyout"]["parts"].as_array();
            parts.is_some_and(|parts| parts.iter().any(|p| p["id"] == "event weekday 6"))
        });
        click(&format!("event color {color}"));
    };

    make("Volleyball", "6pm", 4);
    bar.until("the editor", |s| !parts(s, "event heading").is_empty());
    bar.picture("editor");
    click("event save");
    // Every week from the 28th to January 10th: the 28th and the 4th.
    bar.until("two dots", |s| dots(s) == 2);
    for (title, color) in [("Lunch", 0), ("Gym", 1), ("Call", 5)] {
        make(title, "9:30", color);
        click("event save");
        bar.until(title, |s| {
            parts(s, "event ").iter().any(|n| n.ends_with(title))
        });
    }
    assert_eq!(dots(&bar.status()), 8);
    bar.picture("dots");

    // Giving one up makes the flyout shorter, and nothing of the taller one stays under it.
    click("add event");
    bar.until("the editor", |s| !parts(s, "event heading").is_empty());
    click("event cancel");
    bar.until("closed", |s| parts(s, "event heading").is_empty());
    bar.picture("cancelled");

    // One of the times is all of them.
    click("event 1 open");
    bar.until("the editor again", |s| !parts(s, "event delete").is_empty());
    click("event delete");
    bar.until("both gone", |s| dots(s) == 6);
    bar.picture("deleted");
    click("event undo");
    bar.until("back", |s| dots(s) == 8);
}

/// The clock and the music next to each other, apart and as one piece, on every kind of ground, with what opens from them.
#[test]
fn the_clock_and_the_music_join_and_clear_glass_is_clear() {
    let _alone = alone();
    let cover = std::env::temp_dir().join(format!("quartz-cover-{}.bmp", std::process::id()));
    std::fs::write(&cover, colourful()).unwrap();
    let song = json!({"app": "", "title": "A song", "artist": "Someone", "position": 10, "end": 200, "cover": cover});
    let bar = bar(&[
        ("QUARTZ_PLAYING", &song.to_string()),
        ("QUARTZ_TODAY", "2026-12-28"),
    ]);
    let width = |s: &Value| {
        let items = s["items"].as_array().unwrap();
        let of = |name: &str| items.iter().position(|item| item["item"] == name).unwrap();
        assert_eq!(of("clock") + 1, of("media"));
        numbers(&s["islands"][0])[2]
    };
    let apart = width(&bar.settled());
    bar.picture("apart");
    // Between others its cover is round by itself.
    let between = r#"{"left":null,"middle":[["clock","media","volume"]],"right":null}"#;
    bar.set("arrangement", between);
    for art in ["full", "left"] {
        bar.set("media.barArt", art);
        std::thread::sleep(Duration::from_millis(400));
        bar.settled();
        bar.picture(&format!("between-{art}"));
    }
    bar.set("media.barArt", "right");
    bar.set(
        "arrangement",
        r#"{"left":null,"middle":[["clock","media"],["volume"]],"right":null}"#,
    );
    bar.until("two groups", |s| {
        s["islands"].as_array().unwrap().len() == 2
    });
    bar.set("media.joinClock", "true");
    bar.until("them joined", |s| width(s) < apart);
    let status = bar.settled();
    bar.picture("joined");
    // Either opens the clock's, over the middle of both, and closes it again.
    let places = status["items"].as_array().unwrap();
    let ends = ["clock", "media"].map(|name| {
        let item = places.iter().find(|item| item["item"] == name).unwrap();
        let width = item["width"].as_f64().unwrap() as i32;
        let middle = bar.middle(Some(name)).0;
        [middle - width / 2, middle + width / 2]
    });
    let both = (ends[0][0] + ends[1][1]) / 2;
    // The title is at the right end of its section.
    let title = ends[1][1] - 30 - numbers(&status["window"])[0];
    let on_the_music = || click_at(bar.input(), title, 20);
    for name in ["clock", "media"] {
        let press = || match name {
            "clock" => click_section(&bar, name),
            _ => on_the_music(),
        };
        press();
        let status = bar.until("the panel", |s| s["flyout"]["kind"] == "Home");
        let [left, _, width, _] = numbers(&status["flyout"]["window"]);
        let middle = left + width / 2;
        assert!((middle - both).abs() <= 2, "{name}: {middle}, not {both}");
        std::thread::sleep(Duration::from_millis(500));
        bar.picture(&format!("joined-opened-by-{name}"));
        press();
        closed(&bar, handle(&status["flyout"]["handle"]));
    }
    // The middle button on either plays or pauses, and opens nothing.
    for (count, name) in ["clock", "media"].into_iter().enumerate() {
        let x = match name {
            "clock" => bar.middle(Some(name)).0 - numbers(&bar.status()["window"])[0],
            _ => title,
        };
        post(bar.input(), WM_MBUTTONDOWN, 0, (x, 20));
        let status = bar.until(name, |s| {
            s["pretended"] == json!(vec!["keys.playPause"; count + 1])
        });
        assert!(status["flyout"].is_null());
    }
    // With a timer's alert there, the music still pauses, and only a click on the alert's pill dismisses it.
    assert!(bar.ask(&["timer", "1s", "Egg"]).0);
    bar.until("it over", |s| s["clock"]["lit"] == true);
    let status = bar.settled();
    bar.picture("alert");
    post(bar.input(), WM_MBUTTONDOWN, 0, (title, 20));
    let paused = json!(vec!["keys.playPause"; 3]);
    let status_after = bar.until("the music", |s| s["pretended"] == paused);
    assert_eq!(status_after["clock"]["lit"], true);
    // It's the last thing of the clock's.
    let items = status["items"].as_array().unwrap();
    let clock = items.iter().find(|item| item["item"] == "clock").unwrap();
    let half = clock["width"].as_f64().unwrap() as i32 / 2;
    let on_pill = bar.middle(Some("clock")).0 + half - 20 - numbers(&status["window"])[0];
    post(bar.input(), WM_MBUTTONDOWN, 0, (on_pill, 20));
    let status = bar.until("it dismissed", |s| s["clock"]["lit"] == false);
    assert_eq!(status["pretended"], paused);
    // The wheel goes to another player from either, as they're one.
    for (count, name) in ["clock", "media"].into_iter().enumerate() {
        let x = match name {
            "clock" => bar.middle(Some(name)).0 - numbers(&bar.status()["window"])[0],
            _ => title,
        };
        post(bar.input(), WM_MOUSEMOVE, 0, (x, 20));
        post(bar.input(), WM_MOUSEWHEEL, 120 << 16, (x, 20));
        bar.until(&format!("another player from the {name}"), |s| {
            s["pretended"][count + 3] == "another player"
        });
    }
    // In the center they're one, whichever it's set for.
    let (_, monitor) = monitor();
    let center = (monitor.left + monitor.right) / 2;
    for name in ["media", "clock"] {
        bar.set("bar.pinToCenter", name);
        bar.until("both in the center", |s| {
            let place = |name: &str| {
                let items = s["items"].as_array().unwrap();
                let item = items.iter().find(|item| item["item"] == name).unwrap();
                let number = |what: &str| item[what].as_f64().unwrap() as i32;
                (number("x"), number("width"))
            };
            let ((clock, _), (media, width)) = (place("clock"), place("media"));
            let island = numbers(&s["islands"][0])[0];
            (island + (clock + media + width) / 2 - center).abs() <= 2
        });
        bar.settled();
        bar.picture(&format!("joined-pinned-{name}"));
    }
    bar.set("bar.pinToCenter", "null");
    bar.settled();
    // Its cover goes where the setting has it, at once, and the controls can be gone.
    for art in ["left", "center", "full"] {
        bar.set("media.barArt", art);
        bar.settled();
        bar.picture(&format!("joined-{art}"));
    }
    bar.set("media.barArt", "right");
    bar.set("media.style", "off");
    let status = bar.settled();
    assert_eq!(status["controls"], json!([null, null, null]));
    bar.picture("no-controls");
    bar.set("media.style", "modern");
    for (name, skin, tint, radius) in [
        ("joined-clear", "glass", "0", "20"),
        ("joined-clear-square", "glass", "0", "0"),
        ("joined-full-tint", "glass", "1", "20"),
        ("joined-half", "glass", "0.5", "20"),
    ] {
        bar.set("skin", skin);
        bar.set("glass.tint", tint);
        bar.set("theme.radius", radius);
        std::thread::sleep(Duration::from_millis(500));
        bar.settled();
        bar.picture(name);
        if radius == "20" {
            let flyout = open(&bar, "clock");
            assert_eq!(flyout["kind"], "Home");
            std::thread::sleep(Duration::from_millis(500));
            bar.picture(&format!("{name}-panel"));
            // The card with the music goes over to the player.
            let window = handle(&flyout["handle"]);
            let (x, y) = at(&flyout, "Open the player");
            click_at(window, x, y);
            let flyout =
                bar.until("the player", |s| s["flyout"]["kind"] == "Player")["flyout"].clone();
            key(handle(&flyout["handle"]), VK_ESCAPE);
            bar.until("it closed", |s| s["flyout"].is_null());
        }
    }
    // With something on both sides nobody sees where the two end, on light and dark.
    bar.set(
        "arrangement",
        r#"{"left":null,"middle":[["workspaces","clock","media","volume"]],"right":null}"#,
    );
    bar.set("theme.radius", "20");
    for skin in ["glass", "solid"] {
        bar.set("skin", skin);
        bar.set("glass.tint", "0");
        for theme in ["catppuccin-latte", "catppuccin-mocha"] {
            bar.set("theme.preset", theme);
            for art in ["center", "full", "right"] {
                bar.set("media.barArt", art);
                std::thread::sleep(Duration::from_millis(400));
                bar.settled();
                bar.picture(&format!("joined-{skin}-{theme}-{art}"));
            }
        }
    }
    assert!(!bar.log().contains("failed"), "{}", bar.log());
    _ = std::fs::remove_file(cover);
}

/// A picture with something else in each corner.
fn colourful() -> Vec<u8> {
    const SIDE: u32 = 128;
    let mut file = b"BM".to_vec();
    for number in [54 + SIDE * SIDE * 4, 0, 54, 40, SIDE, SIDE] {
        file.extend(number.to_le_bytes());
    }
    file.extend([1, 0, 32, 0]);
    file.extend([0; 24]);
    for y in 0..SIDE {
        for x in 0..SIDE {
            file.extend([(x * 2) as u8, 60, 255 - (y * 2) as u8, 255]);
        }
    }
    file
}
