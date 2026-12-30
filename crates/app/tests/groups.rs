//! Any number of groups, on the real program with two bars: how the settings add, fill, move and take them away, and that
//! each does what the three did. The bars share the main monitor meanwhile.

mod common;
#[allow(dead_code)]
#[path = "../../platform/tests/server/mod.rs"]
mod server;

use common::{Running, alone, handle, monitor, numbers};
use serde_json::{Value, json};
use server::Client;
use std::{fs, net::TcpListener};
use windows::Win32::{Foundation::*, UI::Controls::WM_MOUSELEAVE, UI::WindowsAndMessaging::*};

const ALL: [&str; 13] = [
    "workspaces",
    "clock",
    "media",
    "volume",
    "network",
    "cpu",
    "memory",
    "disk",
    "battery",
    "weather",
    "keyboard",
    "limits",
    "power",
];

fn both(status: &Value) -> Vec<&Value> {
    status["bars"].as_array().unwrap().iter().collect()
}

/// How many groups there are, with those that aren't on the bar.
fn count(bar: &Value) -> usize {
    bar["curves"].as_array().unwrap().len()
}

fn islands(bar: &Value) -> Vec<[i32; 4]> {
    bar["islands"]
        .as_array()
        .unwrap()
        .iter()
        .map(numbers)
        .collect()
}

fn group_of(bar: &Value, item: &str) -> Option<u64> {
    let items = bar["items"].as_array().unwrap();
    items.iter().find(|i| i["item"] == item)?["island"].as_u64()
}

#[test]
fn groups_come_and_go_on_every_bar() {
    let _alone = alone();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let (_, all) = monitor();
    let half = (all.left + all.right) / 2;
    let list = std::env::temp_dir().join(format!("quartz-groups-{}.json", std::process::id()));
    let screens = json!([
        {"name": "A", "rect": [all.left, all.top, half, all.bottom], "scale": 1.0, "primary": true},
        {"name": "B", "rect": [half, all.top, all.right, all.bottom], "scale": 1.0, "primary": false},
    ]);
    fs::write(&list, screens.to_string()).unwrap();
    let bar = Running::start(
        listener.local_addr().unwrap().port(),
        &[
            ("QUARTZ_PRETEND", "pointer"),
            ("QUARTZ_MONITOR", ""),
            ("QUARTZ_SCREENS", list.to_str().unwrap()),
            (
                "QUARTZ_PLAYING",
                r#"{"app":"a","title":"A song","position":10,"end":200}"#,
            ),
        ],
    );
    let mut glaze = Client::accept(&listener);
    glaze.greet();
    glaze.send(&server::on_monitors(&[
        ("A", &["1", "2"], "1"),
        ("B", &["8", "9"], "9"),
    ]));
    let file = || -> Value {
        let text = fs::read_to_string(bar.home.join("config.json")).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    };
    let config = |text: Value| {
        bar.until("it saved", |s| s["saved"] == true);
        // In one go, or it could be read half written.
        let new = bar.home.join("config.json.test");
        fs::write(&new, text.to_string()).unwrap();
        fs::rename(new, bar.home.join("config.json")).unwrap();
    };
    bar.until("three on both", |s| {
        [0, 1].iter().all(|at| islands(&s["bars"][*at]).len() == 3)
            && group_of(s, "volume").is_some()
    });

    // The same on both, so that no group is empty on one of them.
    config(json!({"bar": {"primaryMonitorOnly": []}}));
    bar.until("the volume on both", |s| {
        both(s).iter().all(|bar| group_of(bar, "volume").is_some())
    });

    // Groups dragged by their line, from all in the center to one at each side.
    assert!(bar.ask(&["settings"]).0);
    bar.until("the settings", |s| !s["settings"].is_null());
    let page = |name: &str| {
        bar.click(&format!("page {name}"));
        bar.until(name, |s| s["settings"]["page"] == name);
    };
    page("sections");
    let panel = bar.settings();
    bar.settings_picture("all-in-the-center");
    let drag = |what: &str, by: i32| {
        let [x, y, width, height] = bar.place(&format!("arrangement={what}"));
        let group = what.starts_with("group");
        let y = if group {
            y + height - 5
        } else {
            y + height / 2
        };
        let x = x + width / 2;
        let post = |message, down, x: i32| {
            let at = LPARAM(((y as isize) << 16) | (x as isize & 0xffff));
            unsafe { PostMessageW(Some(panel), message, WPARAM(down), at).unwrap() };
        };
        post(WM_LBUTTONDOWN, 1, x);
        for step in 1..=10 {
            post(WM_MOUSEMOVE, 1, x + by * step / 10);
        }
        post(WM_LBUTTONUP, 0, x + by);
    };
    let gap = |a: &[i32; 4], b: &[i32; 4]| b[0] - a[0] - a[2];
    let at_the_ends = |bar: &Value| {
        let (window, islands) = (numbers(&bar["window"]), islands(bar));
        let last = islands.last().unwrap();
        (
            islands[0][0] == window[0],
            last[0] + last[2] == window[0] + window[2],
        )
    };
    drag("group 1", -600);
    bar.until("the first at the left", |s| {
        both(s).iter().all(|bar| at_the_ends(bar) == (true, false))
    });
    drag("group 3", 600);
    let before = bar.until("one at each side", |s| {
        both(s).iter().all(|bar| at_the_ends(bar) == (true, true))
    });
    for bar in both(&before) {
        assert_eq!((count(bar), islands(bar).len()), (3, 3));
        assert_eq!(
            bar["curves"],
            json!([[false, true], [true, true], [true, false]])
        );
    }

    // Held between two groups, it gets a place there, and only there: the bars wait until it's let go.
    let [x, y, width, height] = bar.place("arrangement=cpu");
    let [near, _, wide, _] = bar.place("arrangement=group 2");
    let post = |message, x: i32| {
        let at = LPARAM((((y + height / 2) as isize) << 16) | (x as isize & 0xffff));
        unsafe { PostMessageW(Some(panel), message, WPARAM(1), at).unwrap() };
    };
    let between = (near + wide + bar.place("arrangement=group 3")[0]) / 2;
    post(WM_LBUTTONDOWN, x + width / 2);
    for x in [x + width / 2 - 10, between + 10, between] {
        post(WM_MOUSEMOVE, x);
    }
    let held = bar.until("a place for it", |s| {
        s["settings"]["groups"].as_array().unwrap().len() == 4 && s["settings"]["dragging"] == true
    });
    assert!(both(&held).iter().all(|bar| count(bar) == 3), "{held:#}");
    std::thread::sleep(std::time::Duration::from_millis(500));
    bar.settings_picture("held-between-two");
    post(WM_CAPTURECHANGED, between);
    bar.until("it back", |s| s["settings"]["dragging"] == false);
    page("layout");
    std::thread::sleep(std::time::Duration::from_millis(400));
    bar.settings_picture("layout");
    page("sections");

    // Beside the outer group of a side, a part gets one of its own.
    let middle = |name: &str| {
        let [x, _, width, _] = bar.place(&format!("arrangement={name}"));
        x + width / 2
    };
    let beside = bar.place("arrangement=cpu")[2] / 2;
    let [x, _, width, _] = bar.place("arrangement=group 1");
    drag("cpu", x + width + beside - middle("cpu"));
    bar.until("the processor on its own", |s| {
        let there = |bar: &&Value| group_of(bar, "cpu") == Some(1) && islands(bar).len() == 4;
        both(s).iter().all(there)
    });
    // Once both of the center are gone, so is their group.
    drag("media", middle("cpu") + beside * 3 / 2 - middle("media"));
    bar.until("media beside it", |s| group_of(s, "media") == Some(1));
    drag("clock", middle("cpu") + beside * 3 / 2 - middle("clock"));
    bar.until("three", |s| count(s) == 3);
    // And two on the right: 2/0/2. Changes within a second are one step back.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    drag(
        "memory",
        bar.place("arrangement=group 3")[0] - beside - middle("memory"),
    );
    let status = bar.until("two and two", |s| {
        both(s)
            .iter()
            .all(|bar| islands(bar).len() == 4 && group_of(bar, "memory") == Some(2))
    });
    for bar in both(&status) {
        let islands = islands(bar);
        assert_eq!(at_the_ends(bar), (true, true));
        assert_eq!(
            [gap(&islands[0], &islands[1]), gap(&islands[2], &islands[3])],
            [9; 2]
        );
        assert_eq!(bar["curves"][0], json!([false, true]));
        assert_eq!(bar["curves"][3], json!([true, false]));
        assert_eq!(group_of(bar, "clock"), Some(1));
    }
    bar.settings_picture("two-and-two");
    bar.until("it saved", |s| s["saved"] == true);
    let two = file()["arrangement"].clone();
    assert_eq!(two["middle"], Value::Null);
    assert_eq!(
        two["left"],
        json!([["workspaces"], ["cpu", "clock", "media"]])
    );
    // One step back is the part where it was.
    page("config");
    bar.click("Undo the last change");
    bar.until("it back", |s| count(s) == 3);
    bar.until("it saved", |s| s["saved"] == true);
    config(json!({"bar": {"primaryMonitorOnly": []}, "arrangement": two.clone()}));
    let again = bar.until("two and two again", |s| islands(s) == islands(&status));

    // Clicks, the wheel's neighbours and tips on a group that wasn't there before, and none between them.
    let window = numbers(&again["bars"][1]["window"]);
    let input = handle(&again["bars"][1]["input"]);
    let send = |message, x: i32| unsafe {
        PostMessageW(
            Some(input),
            message,
            WPARAM(0),
            LPARAM((x - window[0]) as isize),
        )
        .unwrap()
    };
    let there = islands(&again["bars"][1]);
    let at = |x, y| unsafe { WindowFromPoint(POINT { x, y }) };
    let middle = there[0][1] + there[0][3] / 2;
    for island in &there {
        let hit = at(island[0] + island[2] / 2, middle);
        let mut class = [0; 80];
        let length = unsafe { GetClassNameW(hit, &mut class) } as usize;
        // What lay over it, if something did.
        let class = String::from_utf16_lossy(&class[..length]);
        assert_eq!(hit, input, "{island:?} {class}");
    }
    for two in there.windows(2) {
        assert_ne!(at((two[0][0] + two[0][2] + two[1][0]) / 2, middle), input);
    }
    bar.set("bar.hoverFade", "always");
    send(WM_MOUSEMOVE, there[3][0] + there[3][2] / 2);
    bar.until("the last one faded, with a tip", |s| {
        s["bars"][1]["faded"] == 3 && s["bars"][0]["faded"].is_null()
    });
    // It goes with its group while the pointer is on it.
    let mut three = two;
    three["right"] = {
        let right = three["right"].as_array().unwrap().iter();
        let all: Vec<_> = right.flat_map(|group| group.as_array().unwrap()).collect();
        json!([all])
    };
    bar.set("arrangement", &three.to_string());
    bar.until("three", |s| {
        count(s) == 3 && islands(&s["bars"][1]).len() == 3
    });
    send(WM_MOUSELEAVE, 0);
    bar.until("nothing faded", |s| s["bars"][1]["faded"].is_null());
    bar.set("bar.hoverFade", "off");

    // Each section on its own, attached, with a background and what's behind each looked at.
    let single: Vec<_> = ALL.iter().map(|item| json!([item])).collect();
    let most = |counts: [usize; 2]| {
        let part = |from: usize, to: usize| match to - from {
            0 => Value::Null,
            _ => json!(single[from..to]),
        };
        let [left, middle] = [counts[0], counts[0] + counts[1]];
        json!({
            "bar": {"attached": true, "gradient": "solid", "primaryMonitorOnly": []},
            "theme": {"adaptive": true},
            "sections": {"disk": true, "keyboard": true},
            "arrangement": {"left": part(0, left), "middle": part(left, middle), "right": part(middle, ALL.len())},
        })
    };
    for counts in [[4, 3], [0, ALL.len()]] {
        config(most(counts));
        let status = bar.until("as many as there can be", |s| {
            [0, 1].iter().all(|at| {
                let bar = &s["bars"][*at];
                let shown = bar["groups"].as_array().unwrap();
                let light =
                    |group: &Value| bar["lightness"][group.as_u64().unwrap() as usize].is_number();
                count(bar) == ALL.len()
                    && group_of(bar, "keyboard").is_some()
                    && shown.len() == bar["items"].as_array().unwrap().len()
                    && shown.iter().all(light)
            })
        });
        for at in [0, 1] {
            let bar = &status["bars"][at];
            let window = numbers(&bar["window"]);
            let islands = islands(bar);
            assert!(islands.len() >= 7, "{bar:#}");
            assert!(islands[0][0] >= window[0]);
            assert!(
                islands.last().unwrap()[0] + islands.last().unwrap()[2] <= window[0] + window[2]
            );
            assert!(
                islands
                    .windows(2)
                    .all(|two| two[1][0] >= two[0][0] + two[0][2]),
                "{islands:?}"
            );
        }
    }
    // A click reaches the workspaces in a group of their own, and one far from them.
    let status = bar.settled();
    let first = islands(&status["bars"][1])[0];
    send(WM_LBUTTONDOWN, first[0] + 18);
    send(WM_LBUTTONUP, first[0] + 18);
    assert_eq!(glaze.next(), "command focus --workspace 8");
    let groups = status["bars"][1]["groups"].as_array().unwrap();
    let volume = group_of(&status["bars"][1], "volume").unwrap();
    let place = groups.iter().position(|group| *group == volume).unwrap();
    let volume = islands(&status["bars"][1])[place];
    send(WM_MBUTTONDOWN, volume[0] + volume[2] / 2);
    send(WM_MBUTTONUP, volume[0] + volume[2] / 2);
    bar.until("it muted, as far as it's told", |s| {
        s["pretended"] == json!(["keys.mute"])
    });
    // The sign for click-through is beside the workspaces of each.
    bar.set("bar.clickThrough", "true");
    bar.until("the sign", |s| {
        both(s)
            .iter()
            .all(|bar| bar["beside"]["through"].is_array())
    });
    bar.set("bar.clickThrough", "false");

    // From the most to one, and back to the file as it was before there was any choice.
    config(json!({"arrangement": {"left": null, "middle": [ALL], "right": null}}));
    bar.until("one", |s| {
        [0, 1].iter().all(|at| islands(&s["bars"][*at]).len() == 1)
    });
    let old = json!({"left": ["cpu"], "middle": ["clock"], "right": ["workspaces"]});
    for (placement, ends) in [("islands", (false, false)), ("spread", (true, true))] {
        config(json!({"bar": {"groupPlacement": placement}, "arrangement": old}));
        bar.until("three as in an old file", |s| {
            count(s) == 3
                && group_of(s, "cpu") == Some(0)
                && group_of(s, "workspaces") == Some(2)
                && at_the_ends(&s["bars"][0]) == ends
        });
    }
    assert!(bar.ask(&["quit"]).0);
    let log = bar.log();
    assert!(
        !log.contains("failed") && !log.contains("crashed") && !log.contains("ignored"),
        "{log}"
    );
    _ = fs::remove_file(&list);
}

/// Workspaces come a moment after the rest. The clock was at the end of the bar until then, and stayed straight there.
#[test]
fn a_group_is_round_again_once_another_is_at_the_end() {
    let _alone = alone();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let bar = Running::start(
        listener.local_addr().unwrap().port(),
        &[("QUARTZ_PRETEND", "pointer")],
    );
    let mut glaze = Client::accept(&listener);
    glaze.greet();
    let arrangement = json!({
        "left": [["workspaces"], ["clock"]],
        "middle": [["media", "keyboard"]],
        "right": [["volume", "network", "cpu"], ["memory", "disk", "battery", "weather"]],
    });
    bar.set("arrangement", &arrangement.to_string());
    let ends = |wanted: Value| {
        bar.until("the ends", |s| {
            s["bars"][0]["curves"] == wanted
                && s["bars"][0]["islands"].as_array().unwrap().len() >= 3
        })
    };
    let (both, right) = ([true, true], [true, false]);
    ends(json!([both, [false, true], both, both, right]));
    bar.picture("no-workspaces-yet");
    let monitor = bar.status()["monitor"].as_str().unwrap().to_owned();
    glaze.send(&server::monitors(&monitor, &["1", "2"], "2"));
    ends(json!([[false, true], both, both, both, right]));
    bar.picture("workspaces-came");
    // And back, as when GlazeWM stops.
    drop(glaze);
    ends(json!([both, [false, true], both, both, right]));
}
