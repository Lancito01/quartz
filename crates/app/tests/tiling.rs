//! Auto tiling on the real program, against a stand-in for GlazeWM with a tree of its own: nothing happens while it's off,
//! the settings and keys arrange the windows, and turning it off stops that.

mod common;
#[allow(dead_code)]
#[path = "../../platform/tests/server/mod.rs"]
mod server;

use common::{Running, alone, click_at, handle, monitor, no_game, numbers};
use quartz_core::{
    glaze::{self, Kind, Node, Split},
    keys::Shortcut,
    tiling::{
        Axis,
        tree::{Side, Tree},
    },
};
use serde_json::{Value, json};
use server::{Client, frame};
use std::{
    io::Write,
    net::TcpListener,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};

const SIZE: (f64, f64) = (2560.0, 1440.0);

/// What Windows says when its key is pressed, which goes by its number.
fn press_key(bar: &Running, shortcut: Shortcut) {
    let at = Shortcut::ALL.iter().position(|one| *one == shortcut);
    let number = WPARAM(at.unwrap() + 1);
    unsafe { PostMessageW(Some(bar.main()), WM_HOTKEY, number, LPARAM(0)).unwrap() };
}

struct Stand {
    /// The name of its only monitor.
    device: String,
    tree: Tree,
    commands: Vec<String>,
}

fn told(split: &Split) -> Value {
    let child = |node: &Node| match node {
        Node::Window(tile) => {
            assert_eq!(tile.kind, Kind::Tiling);
            json!({"type": "window", "id": tile.id, "handle": 0, "hasFocus": tile.has_focus, "tilingSize": tile.share,
                "width": tile.width, "height": tile.height, "state": {"type": "tiling"}})
        }
        Node::Split(split) => {
            let mut all = told(split);
            all["type"] = "split".into();
            all
        }
    };
    let way = match split.direction {
        Some(Axis::Vertical) => "vertical",
        _ => "horizontal",
    };
    json!({"id": split.id, "tilingSize": split.share, "tilingDirection": way, "childFocusOrder": split.focus_order,
        "hasFocus": true, "children": split.children.iter().map(child).collect::<Vec<_>>()})
}

impl Stand {
    fn answer(&self) -> Value {
        let focused = self.tree.focused_id().map(|id| id.to_string());
        let split: glaze::Split = self
            .tree
            .told_as(self.tree.root(), SIZE, focused.as_deref());
        let mut first = told(&split);
        let more = json!({"id": "id-1", "name": "1", "displayName": null, "isDisplayed": true, "width": SIZE.0, "height": SIZE.1});
        first
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        json!({"monitors": [{"deviceName": self.device, "width": SIZE.0, "height": SIZE.1, "children": [first,
            {"id": "id-2", "name": "2", "displayName": null, "isDisplayed": false, "hasFocus": false,
             "tilingDirection": "horizontal", "children": []}]}]})
    }

    /// Carries out a command, and gives the event it makes.
    fn carry_out(&mut self, text: &str) -> Option<&'static str> {
        self.commands.push(text.into());
        let words: Vec<_> = text.split(' ').collect();
        assert_eq!(words[..2], ["command", "--id"], "{text}");
        let id: quartz_core::tiling::tree::Id = words[2].into();
        match words[3] {
            "move" => {
                let (axis, side) = match words[5] {
                    "left" => (Axis::Horizontal, Side::Start),
                    "right" => (Axis::Horizontal, Side::End),
                    "up" => (Axis::Vertical, Side::Start),
                    _ => (Axis::Vertical, Side::End),
                };
                assert!(self.tree.step(&id, axis, side), "off the edge: {text}");
                Some("focused_container_moved")
            }
            "set-tiling-direction" => {
                let axis = if words[4] == "vertical" {
                    Axis::Vertical
                } else {
                    Axis::Horizontal
                };
                self.tree.aim(&id, axis);
                Some("tiling_direction_changed")
            }
            "size" => {
                let axis = if words[4] == "--width" {
                    Axis::Horizontal
                } else {
                    Axis::Vertical
                };
                let percent: f64 = words[5].trim_end_matches('%').parse().unwrap();
                self.tree.size_to(&id, axis, percent / 100.0);
                None
            }
            "focus" => {
                self.tree.click(&id);
                None
            }
            _ => panic!("{text}"),
        }
    }
}

fn event(kind: &str) -> Vec<u8> {
    let data = json!({"eventType": kind});
    frame(&json!({"messageType": "event_subscription", "data": data}).to_string())
}

fn serve(mut client: Client, stand: Arc<Mutex<Stand>>) {
    // Nothing is said while pictures are made.
    client.wait_for(Duration::from_secs(60));
    let start = Instant::now();
    while let Some(asked) = client.hear() {
        println!("{:.2} asked: {asked}", start.elapsed().as_secs_f64());
        let mut stand = stand.lock().unwrap();
        let (data, event) = match asked.as_str() {
            "query monitors" => (stand.answer(), None),
            "query paused" => (json!(false), None),
            "query binding-modes" => (json!({"bindingModes": []}), None),
            text if text.starts_with("sub ") => (json!({"subscriptionId": "s"}), None),
            "unsub --id s" => (json!(null), None),
            text => (json!({}), stand.carry_out(text).map(self::event)),
        };
        client.send(&event.unwrap_or_default());
        let answer = json!({"messageType": "client_response", "clientMessage": asked, "error": null, "success": true, "data": data});
        client.send(&frame(&answer.to_string()));
    }
    println!("{:.2} gone", start.elapsed().as_secs_f64());
}

#[test]
fn settings_and_keys_arrange_the_windows() {
    let _alone = alone();
    no_game();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let bar = Running::start(
        listener.local_addr().unwrap().port(),
        &[("QUARTZ_PRETEND", "pointer")],
    );
    let mut tree = Tree::empty();
    for id in ["a", "b", "c", "d"] {
        tree.open(id.into());
    }
    let commands = Vec::new();
    let device = "D".into();
    let stand = Arc::new(Mutex::new(Stand {
        device,
        tree,
        commands,
    }));
    let client = Client::accept(&listener);
    let server = std::thread::spawn({
        let stand = stand.clone();
        move || serve(client, stand)
    });
    let count = || stand.lock().unwrap().commands.len();
    // Left, top, width and height of each window, in hundredths of the workspace.
    let placed = |what: &str, wanted: [[i64; 4]; 4]| {
        let near = |s: &Value| {
            ["a", "b", "c", "d"]
                .iter()
                .zip(&wanted)
                .all(|(id, wanted)| {
                    let there = &s["tiling"]["windows"][id];
                    (0..4).all(|i| {
                        there[i]
                            .as_f64()
                            .is_some_and(|n| (n * 100.0 - wanted[i] as f64).abs() < 1.5)
                    })
                })
        };
        bar.until(what, near)
    };
    let columns = [0, 25, 50, 75].map(|x| [x, 0, 25, 100]);
    let grid = [
        [0, 0, 50, 50],
        [50, 0, 50, 50],
        [0, 50, 50, 50],
        [50, 50, 50, 50],
    ];
    let rows = [0, 25, 50, 75].map(|y| [0, y, 100, 25]);
    let master = [
        [0, 0, 55, 100],
        [55, 0, 45, 33],
        [55, 33, 45, 33],
        [55, 67, 45, 33],
    ];

    // Off, as it is at first, it says nothing.
    placed("the windows as they were", columns);
    assert_eq!(bar.status()["tiling"]["on"], false);
    assert_eq!(count(), 0);

    assert!(bar.ask(&["settings"]).0);
    bar.until("the settings", |s| !s["settings"].is_null());
    bar.click("page tiling");
    bar.until("the page", |s| s["settings"]["page"] == "tiling");
    bar.settings_picture("off");
    bar.click("tiling.layout=grid");
    bar.until("the layout", |s| s["tiling"]["layout"] == "grid");
    assert_eq!(count(), 0);
    bar.click("autoTiling");
    let status = placed("a grid", grid);
    assert_eq!(status["tiling"]["refused"], false);
    bar.click("tiling.layout=master");
    placed("a master", master);
    bar.settings_picture("master");

    // Only for the workspace that's there.
    bar.click("Where=workspace 1");
    bar.until("the place", |s| s["settings"]["place"] == "workspace 1");
    bar.click("tiling.layout=rows");
    placed("rows", rows);
    let file = || -> Value {
        let text = std::fs::read_to_string(bar.home.join("config.json")).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    };
    bar.soon("it saved", || {
        file()["tiling"] == json!({"layout": "master", "workspaces": {"1": "rows"}})
    });
    bar.settings_picture("workspace");
    bar.click("Its own settings");
    placed("a master again", master);

    let key = |shortcut| press_key(&bar, shortcut);
    key(Shortcut::NextLayout);
    bar.until("the next", |s| s["tiling"]["layout"] == "center");
    key(Shortcut::PreviousLayout);
    placed("the one before", master);
    stand
        .lock()
        .unwrap()
        .tree
        .size_to("a", Axis::Horizontal, 0.7);
    key(Shortcut::ResetLayout);
    placed("the usual sizes", master);
    key(Shortcut::AutoTiling);
    bar.until("off", |s| s["tiling"]["on"] == false);
    let before = count();
    key(Shortcut::NextLayout);
    key(Shortcut::ResetLayout);
    bar.click("tiling.layout=columns");
    bar.until("another layout", |s| s["tiling"]["layout"] == "columns");
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(count(), before, "{:#?}", stand.lock().unwrap().commands);
    println!("{before} commands in all\n{}", bar.log());

    drop(bar);
    let start = Instant::now();
    while !server.is_finished() && start.elapsed() < Duration::from_secs(2) {
        std::thread::sleep(Duration::from_millis(10));
    }
    server.join().unwrap();
}

fn tree_of(prefix: &str, count: usize) -> Tree {
    let mut tree = Tree::empty();
    for number in 0..count {
        tree.open(format!("{prefix}{number}").into());
    }
    tree
}

fn post(window: HWND, message: u32, wparam: usize, x: i32) {
    let at = LPARAM((20 << 16) | (x as isize & 0xffff));
    unsafe { PostMessageW(Some(window), message, WPARAM(wparam), at).unwrap() };
}

fn part<'a>(status: &'a Value, name: &str) -> Option<&'a Value> {
    let parts = status["flyout"]["parts"].as_array()?;
    parts
        .iter()
        .find(|part| part["name"] == name || part["id"] == name)
}

/// The windows on the map, with where they are and how strong they're drawn.
fn map(status: &Value) -> Vec<(String, [f64; 4], f64)> {
    serde_json::from_value(status["map"].clone()).unwrap_or_default()
}

/// Where the section starts on the screen.
fn workspaces_start(status: &Value) -> Option<f64> {
    let mut items = status["items"].as_array()?.iter();
    let item = items.find(|one| one["item"] == "workspaces")?;
    let groups = status["groups"].as_array()?;
    let at = groups.iter().position(|group| *group == item["island"])?;
    Some(status["islands"][at][0].as_f64()? + item["x"].as_f64()?)
}

fn start_of_windows(status: &Value) -> f64 {
    status["beside"]["windows"][0][0].as_f64().unwrap()
}

#[test]
fn the_map_follows_the_windows_and_its_flyout_picks_a_layout() {
    let _alone = alone();
    no_game();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let bar = Running::start(
        listener.local_addr().unwrap().port(),
        &[("QUARTZ_PRETEND", "pointer")],
    );
    let stand = Arc::new(Mutex::new(Stand {
        device: monitor().0,
        tree: tree_of("a", 4),
        commands: Vec::new(),
    }));
    let client = Client::accept(&listener);
    let mut writer = client.writer();
    let server = std::thread::spawn({
        let stand = stand.clone();
        move || serve(client, stand)
    });
    let mut say = |bytes: Vec<u8>| {
        let _turn = stand.lock().unwrap();
        writer.write_all(&bytes).unwrap();
        println!("said {} bytes", bytes.len());
    };
    // What was picked on the flyout is written a moment later, over anything that's set in between.
    let saved = || bar.until("it saved", |s| s["saved"] == true);
    let layout = |s: &Value| {
        s["tiling"]["layout"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    };

    let press = |status: &Value, name: &str| {
        let [left, top, wide, tall] = numbers(&part(status, name).unwrap()["place"]);
        let window = numbers(&status["flyout"]["window"]);
        let at = (left + wide / 2 - window[0], top + tall / 2 - window[1]);
        click_at(handle(&status["flyout"]["handle"]), at.0, at.1);
    };

    // It's there while auto tiling is off too, dimmer, with the windows as they are.
    let has_map = |s: &Value| s["beside"]["layout"].is_array();
    let status = bar.until("the windows", |s| map(s).len() == 4);
    let faint = |s: &Value| map(s).iter().all(|w| w.2 < 0.7);
    assert!(has_map(&status) && faint(&status), "{status:#}");
    let commands = || stand.lock().unwrap().commands.len();
    bar.settled();
    bar.picture("off");
    let x = bar.map_middle();
    // Only a click does something then. The layout it was on is picked, and tiling with it, as one step.
    post(
        bar.input(),
        WM_MOUSEWHEEL,
        usize::from((-120i16) as u16) << 16,
        x,
    );
    post(bar.input(), WM_MBUTTONDOWN, 0, x);
    post(bar.input(), WM_MBUTTONUP, 0, x);
    click_at(bar.input(), x, 20);
    let status = bar.until("the flyout while off", |s| part(s, "turn on").is_some());
    let usual = layout(&status);
    assert_eq!(
        (status["undo"].as_u64(), commands()),
        (Some(0), 0),
        "{status:#}"
    );
    let parts = status["flyout"]["parts"].as_array().unwrap();
    assert!(parts.iter().all(|part| part["value"] != true), "{parts:#?}");
    bar.picture("off-flyout");
    press(&status, "Master stack");
    let status = bar.until("on", |s| s["tiling"]["on"] == true && layout(s) == "master");
    assert_eq!(status["undo"], 1);
    bar.until("bright", |s| !faint(s));
    post(handle(&status["flyout"]["handle"]), WM_KEYDOWN, 0x1b, 0);
    bar.until("it closed", |s| s["flyout"].is_null());
    assert_ne!(usual, "master");
    saved();
    // The flyout sets it for this workspace only.
    bar.set("tiling.workspaces", "{}");
    bar.set("tiling.layout", "columns");
    bar.until("columns", |s| layout(s) == "columns");
    let status = bar.until("four on the map", |s| map(s).len() == 4);
    assert_eq!(map(&status).iter().filter(|w| w.2 > 0.8).count(), 1);
    bar.picture("columns");
    // The sign that clicks go through is right beside it, and alone without GlazeWM, as below.
    bar.set("bar.clickThrough", "true");
    let status = bar.until("the sign", |s| s["beside"]["through"].is_array());
    let start = |name: &str| status["beside"][name][0].as_f64().unwrap();
    assert!(start("layout") < start("through") && start("through") < start_of_windows(&status));
    bar.picture("click-through");
    // Without the numbers it's the map that comes first.
    let first = |s: &Value| {
        let start = |name: &str| s["beside"][name][0].as_f64();
        start("layout").zip(workspaces_start(s))
    };
    bar.set("workspaces.showNames", "false");
    bar.until("no numbers", |s| {
        first(s).is_some_and(|(map, all)| (map - all).abs() < 1.5)
    });
    bar.picture("without-names");
    bar.set("workspaces.showNames", "true");
    bar.until("the numbers", |s| {
        first(s).is_some_and(|(map, all)| map > all + 10.0)
    });
    bar.set("bar.clickThrough", "false");
    bar.until("no sign", |s| s["beside"]["through"].is_null());

    // The wheel, also in quick steps.
    let status = bar.settled();
    let x = bar.map_middle();
    let wheel = |down: bool| {
        let delta: i16 = if down { -120 } else { 120 };
        post(bar.input(), WM_MOUSEMOVE, 0, x);
        post(
            bar.input(),
            WM_MOUSEWHEEL,
            usize::from(delta as u16) << 16,
            x,
        );
    };
    let first = layout(&status);
    wheel(true);
    let second = layout(&bar.until("the next", |s| layout(s) != first));
    wheel(false);
    bar.until("back", |s| layout(s) == first);
    for down in [true, true, true, false, false] {
        wheel(down);
    }
    bar.until("one further", |s| layout(s) == second);

    // The flyout.
    click_at(bar.input(), x, 20);
    let status = bar.until("the flyout", |s| part(s, "Grid").is_some());
    press(&status, "Grid");
    let status = bar.until("a grid", |s| {
        layout(s) == "grid" && part(s, "Grid").is_some_and(|p| p["value"] == true)
    });
    bar.until("a grid on the map", |s| {
        let all = map(s);
        all.iter().any(|w| w.1[1] > all[0].1[1])
    });
    saved();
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
    // Tiling off for this workspace, and on again.
    press(&status, "tile here");
    let status = bar.until("off here", |s| layout(s) == "off");
    post(handle(&status["flyout"]["handle"]), WM_KEYDOWN, 0x1b, 0);
    bar.until("closed", |s| s["flyout"].is_null());
    // Its key opens and closes it too.
    for (what, open) in [("opened by key", true), ("closed by key", false)] {
        press_key(&bar, Shortcut::OpenTiling);
        bar.until(what, |s| s["flyout"].is_null() != open);
    }

    // However many windows there are, on a map that's there either way.
    for (prefix, count) in [("b", 1), ("c", 0), ("d", 24)] {
        stand.lock().unwrap().tree = tree_of(prefix, count);
        say(event("focus_changed"));
        // An empty workspace shows faintly what its layout would look like.
        let status = bar.until("as many", |s| {
            let all = map(s);
            let made_up = all.iter().filter(|w| w.0.starts_with("sample")).count();
            let there = if count == 0 {
                made_up > 0 && all.iter().all(|w| w.2 < 0.5)
            } else {
                all.len() == count && made_up == 0
            };
            there && has_map(s)
        });
        let room = numbers(&status["islands"][0]);
        assert!(map(&status).iter().all(|w| w.1[2] >= 1.0 && w.1[3] >= 1.0));
        assert!(
            map(&status).iter().all(|w| w.1[3] <= f64::from(room[3])),
            "{status:#}"
        );
        if count == 24 {
            bar.picture("many");
        }
    }

    // A middle click puts back what was moved by hand.
    stand.lock().unwrap().tree = tree_of("e", 3);
    say(event("focus_changed"));
    saved();
    bar.set("tiling.layout", "columns");
    bar.settled();
    let x = bar.map_middle();
    bar.until("columns", |s| layout(s) == "off" || layout(s) == "columns");
    click_at(bar.input(), x, 20);
    let status = bar.until("the flyout again", |s| part(s, "tile here").is_some());
    press(&status, "tile here");
    let wide = |s: &Value| {
        let there = &s["tiling"]["windows"]["e0"][2];
        there.as_f64().unwrap_or(0.0)
    };
    bar.until("thirds", |s| (wide(s) - 0.333).abs() < 0.02);
    stand
        .lock()
        .unwrap()
        .tree
        .size_to("e0", Axis::Horizontal, 0.7);
    say(event("focused_container_moved"));
    bar.until("it's wider", |s| (wide(s) - 0.7).abs() < 0.02);
    post(bar.input(), WM_MBUTTONDOWN, 0, x);
    post(bar.input(), WM_MBUTTONUP, 0, x);
    bar.until("thirds again", |s| (wide(s) - 0.333).abs() < 0.02);

    // Paused, the map stays. Gone, it goes, and the flyout says why.
    say(server::paused(true));
    bar.until("paused", |s| {
        part(s, "note").is_some_and(|p| p["text"].as_str().is_some_and(|t| t.contains("paused")))
    });
    saved();
    bar.set("autoTiling", "false");
    bar.until("off", |s| {
        has_map(s) && faint(s) && part(s, "turn on").is_some()
    });
    bar.set("autoTiling", "true");
    bar.until("on", |s| has_map(s) && part(s, "Grid").is_some());
    writer.shutdown(std::net::Shutdown::Both).unwrap();
    drop(listener);
    bar.until("gone", |s| !has_map(s) && part(s, "Grid").is_none());
    bar.picture("gone");
    bar.set("bar.clickThrough", "true");
    bar.until("the sign without GlazeWM", |s| {
        let sign = s["beside"]["through"][0].as_f64().zip(workspaces_start(s));
        sign.is_some_and(|(sign, all)| (sign - all).abs() < 1.5) && s["beside"]["layout"].is_null()
    });
    let log = bar.log();
    assert!(
        !log.contains("crashed") && !log.contains("panicked"),
        "{log}"
    );
    drop(bar);
    server.join().unwrap();
}
