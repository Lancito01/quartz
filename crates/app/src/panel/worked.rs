//! Tests that work the settings window with keys and the pointer, on one that never shows.

use super::*;
use crate::access::Access;
use windows::{
    System::DispatcherQueueController,
    UI::Composition::Compositor,
    Win32::{
        System::WinRT::{
            Composition::ICompositorDesktopInterop, CreateDispatcherQueueController,
            DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions,
        },
        UI::WindowsAndMessaging::{CreateWindowExW, WINDOW_EX_STYLE, WS_POPUP},
    },
};

fn workspaces() -> Item {
    Item::named("workspaces").expect("it's built in")
}

fn clock() -> Item {
    Item::named("clock").expect("it's built in")
}

fn media() -> Item {
    Item::named("media").expect("it's built in")
}

fn volume() -> Item {
    Item::named("volume").expect("it's built in")
}

fn network() -> Item {
    Item::named("network").expect("it's built in")
}

/// The sections these tests were written with. Only they're counted, so that a new one fails none.
fn known() -> [Item; 15] {
    use quartz_core::settings::items::*;
    let weather = Item::named("weather").expect("it's built in");
    let keyboard = Item::named("keyboard").expect("it's built in");
    let power = Item::named("power").expect("it's built in");
    let limits = Item::named("limits").expect("it's built in");
    let network = network();
    let volume = volume();
    let [cpu, memory, disk, battery] = meters();
    let tray = Item::named("tray").expect("it's built in");
    [
        workspaces(),
        clock(),
        media(),
        volume,
        network,
        cpu,
        memory,
        disk,
        battery,
        weather,
        keyboard,
        tray,
        limits,
        power,
        Gear,
    ]
}

fn meters() -> [Item; 4] {
    ["cpu", "memory", "disk", "battery"].map(|name| Item::named(name).expect("it's built in"))
}

fn named(name: &str) -> Item {
    Item::named(name).expect("it's built in")
}

/// The settings with every other section switched off and first of all. The map is then as these tests know it, and
/// the box of hidden ones has `others()` more before theirs.
fn others() -> impl Iterator<Item = Item> {
    Item::all()
        .iter()
        .copied()
        .filter(|item| !known().contains(item))
}

fn as_known(text: &str) -> String {
    let others = others();
    let others: Vec<_> = others.map(|item| serde_json::json!(item)).collect();
    let mut file: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
    if file.is_null() {
        file = serde_json::json!({});
    }
    for name in &others {
        let there = &mut file["sections"][name.as_str().unwrap()];
        if there.is_null() {
            *there = false.into();
        }
    }
    if file["arrangement"].is_null() {
        let groups = Settings::default().arrangement.groups();
        let mut groups = serde_json::json!(groups);
        for group in groups.as_array_mut().unwrap() {
            let group = group.as_array_mut().unwrap();
            group.retain(|name| !others.contains(name));
        }
        let first = &mut groups.as_array_mut().unwrap()[0];
        first.as_array_mut().unwrap().splice(0..0, others.clone());
        file["arrangement"] = serde_json::json!({"left": null, "middle": groups, "right": null});
    }
    file.to_string()
}

/// The window, and the settings it asks to change, which it's shown as by the program.
struct Worked {
    panel: Panel,
    text: String,
    base: Shown,
    _queue: DispatcherQueueController,
}

impl Worked {
    fn new(text: &str, base: Shown) -> Self {
        let options = DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_NONE,
        };
        let _queue = unsafe { CreateDispatcherQueueController(options) }.unwrap();
        let mover = Mover::new(Compositor::new().unwrap());
        let painter = Painter::new(&mover.compositor, 1.0).unwrap();
        let (class, style) = (h!("Static"), WINDOW_EX_STYLE(0));
        let window = unsafe {
            CreateWindowExW(
                style, class, None, WS_POPUP, 0, 0, 9, 9, None, None, None, None,
            )
        }
        .unwrap();
        let interop: ICompositorDesktopInterop = mover.compositor.cast().unwrap();
        let target = unsafe { interop.CreateDesktopWindowTarget(window, false) }.unwrap();
        let panel = Panel::new(
            &mover,
            &painter,
            window,
            target,
            shown(text, &base),
            1.0,
            HEIGHT as i32,
            Access::new(window, |_, _| {}),
        );
        Self {
            panel: panel.unwrap(),
            text: text.into(),
            base,
            _queue,
        }
    }

    /// Shows other settings, as when the file changed.
    fn show(&mut self, text: &str) {
        self.text = text.into();
        self.panel.update(shown(text, &self.base)).unwrap();
    }

    fn settings(&self) -> &Settings {
        &self.panel.shown.settings
    }

    /// Does something and what it asks for. Gives the paths of the settings that changed.
    fn input(&mut self, input: Input) -> Vec<&'static str> {
        let changes = match self.panel.input(input).unwrap() {
            Some(Ask::Set(path, value)) => vec![(path, value)],
            Some(Ask::SetAll(changes)) => changes,
            Some(Ask::Explained) => {
                self.base.explain = false;
                Vec::new()
            }
            _ => Vec::new(),
        };
        let mut paths = Vec::new();
        for (path, value) in changes {
            self.text = Settings::edit(&self.text, path, value).unwrap();
            paths.push(path);
        }
        if !paths.is_empty() {
            self.show(&self.text.clone());
        }
        paths
    }

    fn press(&mut self, key: VIRTUAL_KEY, held: &str) -> Vec<&'static str> {
        self.input(Input::Key(Combo {
            key: key.0,
            ctrl: held.contains("ctrl"),
            shift: held.contains("shift"),
            ..Combo::default()
        }))
    }

    /// How many parts are in each group, at each side.
    fn sizes(&self) -> [Vec<usize>; 3] {
        let arrangement = &self.settings().arrangement;
        let groups = arrangement.groups();
        let map = self.panel.page.map.as_ref();
        assert!(map.is_none_or(|map| map.groups().len() == groups.len()));
        let sides = arrangement.sides();
        let known = |group: &Vec<Item>| group.iter().filter(|item| known().contains(item)).count();
        sides.map(|side| groups[side].iter().map(known).collect())
    }

    /// The parts on the picture of the bar, as they're drawn.
    fn bar(&self) -> Vec<Item> {
        let map = self.panel.page.map.as_ref().unwrap();
        let all = map.parts().into_iter().map(|(item, _)| item);
        all.filter(|item| known().contains(item)).collect()
    }

    /// Takes something to another place, and lets go of it there.
    fn drag(&mut self, name: &str, to: (i32, i32)) -> Vec<&'static str> {
        let (x, y) = self.middle(name);
        self.input(Input::Down(x, y));
        for step in 1..=4 {
            let at = |from: i32, to: i32| from + (to - from) * step / 4;
            self.input(Input::Move(at(x, to.0), at(y, to.1)));
        }
        self.input(Input::Up(to.0, to.1))
    }

    /// Where something is in the window, as the report says.
    fn place(&self, name: &str) -> [i32; 4] {
        let report = self.panel.report();
        let place = &report["places"][name];
        assert!(place.is_array(), "{name}: {report:#}");
        std::array::from_fn(|at| place[at].as_i64().unwrap() as i32)
    }

    fn middle(&self, name: &str) -> (i32, i32) {
        let [x, y, width, height] = self.place(name);
        (x + width / 2, y + height / 2)
    }

    /// Scrolls it into view first.
    fn click(&mut self, name: &str) -> Vec<&'static str> {
        let far = self.middle(name).1 - HEIGHT as i32 / 2;
        self.input(Input::Wheel((-far as f32 / 0.75) as i32));
        let (x, y) = self.middle(name);
        self.input(Input::Down(x, y));
        self.input(Input::Up(x, y))
    }
}

fn shown(text: &str, base: &Shown) -> Shown {
    let settings = Settings::read(&as_known(text)).0;
    Shown {
        places: Tiling::default().places(&[]),
        tiling: settings.tiling.clone(),
        settings,
        ..base.clone()
    }
}

/// The marked tile is drawn around the one that's set, however it was set.
#[test]
fn every_list_marks_what_is_set() {
    let start = r#"{"skin":"glass","theme":{"adaptive":true,"preset":"catppuccin-frappe"}}"#;
    let mut worked = Worked::new(start, Shown::default());
    let drawn = |worked: &Worked, path: &str| worked.panel.report()["drawn"][path].clone();
    let (family, side, dark) = ("palette.family", "palette.side", "palette.dark");
    assert_eq!(drawn(&worked, family), "catppuccin");
    assert_eq!(drawn(&worked, dark), "catppuccin-frappe");
    for (path, name) in [
        (dark, "catppuccin-macchiato"),
        (family, "rose-pine"),
        (dark, "rose-pine-moon"),
        (family, "nord"),
        (family, "tau"),
    ] {
        assert_eq!(worked.click(&format!("{path}={name}")), [path]);
        assert_eq!(drawn(&worked, path), name, "{path}");
        let spoken = worked.panel.spoken().into_iter();
        let marked: Vec<_> = spoken
            .filter(|(node, ..)| node.id.starts_with(path))
            .filter(|(node, ..)| node.role == quartz_core::flyout::Role::Choice(true))
            .map(|(node, ..)| node.id)
            .collect();
        assert_eq!(marked, [format!("{path}={name}")]);
    }
    worked.show(start);
    assert_eq!(drawn(&worked, dark), "catppuccin-frappe");
    worked.click("theme.adaptive");
    // Light has one variant, so there's nothing to pick from.
    worked.click("palette.side=light");
    assert_eq!(drawn(&worked, side), "light");
    assert!(drawn(&worked, dark).is_null());
    worked.click("palette.side=dark");
    assert_eq!(drawn(&worked, dark), "catppuccin-frappe");
    worked.panel.turn_to("tiling").unwrap();
    worked.click("tiling.layout=grid");
    assert_eq!(drawn(&worked, "tiling.layout"), "grid");
}

/// Groups come and go as parts are moved, with nothing but keys.
#[test]
fn groups_can_be_arranged_by_keyboard() {
    let mut worked = Worked::new("", Shown::default());
    let sizes =
        |[left, center, right]: [&[usize]; 3]| [left.to_vec(), center.to_vec(), right.to_vec()];
    let mut press = |key, held: &str| {
        worked.press(key, held);
        let picked = worked.panel.picked;
        (worked.sizes(), (picked, pages()[worked.panel.index].id))
    };
    press(VK_TAB, "ctrl");
    press(VK_TAB, "");
    // On the map: another part of the bar, which goes to the next group and back.
    press(VK_TAB, "");
    assert_eq!(press(VK_LEFT, "").1, (clock(), "sections"));
    press(VK_RIGHT, "");
    // Past the end of its group it gets one of its own, and then it's at the start of the next.
    let own = sizes([&[], &[1, 1, 1, 12], &[]]);
    assert_eq!(press(VK_RIGHT, "ctrl").0, own);
    assert_eq!(press(VK_RIGHT, "ctrl").0, sizes([&[], &[1, 1, 13], &[]]));
    assert_eq!(press(VK_LEFT, "ctrl").0, own);
    assert_eq!(press(VK_LEFT, "ctrl").0, sizes([&[], &[1, 2, 12], &[]]));
    // Its whole group goes past the one beside it, to the other side, and back.
    let moved = press(VK_LEFT, "ctrl shift").0;
    assert_eq!(moved, sizes([&[], &[2, 1, 12], &[]]));
    assert_eq!(press(VK_LEFT, "ctrl shift").0, sizes([&[2], &[1, 12], &[]]));
    press(VK_RIGHT, "ctrl shift");
    let back = press(VK_RIGHT, "ctrl shift").0;
    assert_eq!(back, sizes([&[], &[1, 2, 12], &[]]));
    // To the very end, and a group that nothing is left of goes.
    for _ in 0..30 {
        press(VK_RIGHT, "ctrl");
    }
    let end = sizes([&[], &[1, 1, 12], &[1]]);
    assert_eq!(press(VK_RIGHT, "ctrl").0, end);
    for _ in 0..30 {
        press(VK_LEFT, "");
    }
    assert_eq!(press(VK_RIGHT, "").1.0, clock());
    assert_eq!(press(VK_RIGHT, "ctrl").0, sizes([&[], &[1, 13], &[1]]));
    let said = |id: &str| {
        let spoken = worked.panel.spoken().into_iter();
        let mut names = spoken.map(|(node, ..)| (node.id, node.name));
        names.find(|(there, _)| there == id).unwrap().1
    };
    assert!(said("arrangement=clock").ends_with("Clock, group 2 of 2 in the center"));
    assert!(said("arrangement=media").ends_with("Media, group 1 of 1 on the right"));
    assert!(said("arrangement help").contains("With Ctrl"));

    // A group that's held by its line follows the pointer, and goes to the right side in the end.
    worked.show("");
    worked.panel.turn_to("sections").unwrap();
    let [x, y, width, height] = worked.place("arrangement=group 3");
    let (left, middle, line) = (x, x + width / 2, y + height - 5);
    let mut moved = |input: fn(i32, i32) -> Input, by: i32| {
        let asked = worked.input(input(middle + by, line));
        let drag = worked.panel.drag.as_ref();
        let counts = drag.and_then(|drag| drag.to()).map(|(to, _)| to.counts());
        (
            asked,
            counts,
            worked.panel.page.map.as_ref().unwrap().groups(),
        )
    };
    moved(Input::Down, 0);
    assert_eq!(moved(Input::Move, 2).1, None);
    let (center, right) = ([0, 3, 0], [0, 2, 1]);
    for (by, counts) in [(20, center), (180, right), (-60, center), (150, right)] {
        let (_, there, groups) = moved(Input::Move, by);
        assert_eq!(there, Some(counts), "{by}");
        let mut away = groups.iter().map(|at| (at - (left + by) as f32).abs());
        assert!(away.any(|away| away <= 1.0), "{by}: {groups:?}");
    }
    assert_eq!(moved(Input::Up, 150).0, ["arrangement"]);
    let there = worked.settings().arrangement.groups();
    assert_eq!(there[2][0], volume());
}

/// A part that's dropped between two groups, or beside the outer one, gets a group of its own, and one that nothing is left
/// of goes. On the way it's always where the pointer is, and following that starts nothing.
#[test]
fn groups_come_and_go_as_parts_are_dragged() {
    let mut worked = Worked::new("", Shown::default());
    worked.panel.turn_to("sections").unwrap();
    let [first, second] =
        ["arrangement=group 1", "arrangement=group 2"].map(|name| worked.place(name));
    let between = ((first[0] + first[2] + second[0]) / 2, first[1] + 20);
    let started = quartz_gfx::moves::started;

    let [x, y, ..] = worked.place("arrangement=cpu");
    let grab = (9, 7);
    worked.input(Input::Down(x + grab.0, y + grab.1));
    let mut still = 0;
    for x in (between.0..x).rev() {
        let before = started();
        worked.input(Input::Move(x, between.1));
        still += usize::from(started() == before);
        let held = worked.panel.page.map.as_ref().unwrap().part_held();
        if let Some((item, (left, top))) = held {
            assert_eq!(item, named("cpu"));
            let away = (left - (x - grab.0) as f32).abs();
            // The top is from the start of the page.
            assert!(away <= 1.0 && top > 0.0, "{left} at {x}");
        }
    }
    assert!(still > 100, "{still}");
    assert_eq!(
        worked.input(Input::Up(between.0, between.1)),
        ["arrangement"]
    );
    assert_eq!(worked.sizes(), [vec![], vec![1, 1, 2, 11], vec![]]);
    assert_eq!(worked.settings().arrangement.groups()[1], [named("cpu")]);
    assert!(
        worked
            .panel
            .page
            .map
            .as_ref()
            .unwrap()
            .part_held()
            .is_none()
    );

    let [x, y, ..] = worked.place("arrangement=group 1");
    worked.drag("arrangement=memory", (x - 8, y + 20));
    assert_eq!(worked.sizes(), [vec![], vec![1, 1, 1, 2, 10], vec![]]);
    assert_eq!(worked.settings().arrangement.groups()[0], [named("memory")]);
    // Onto another, and its own is gone.
    // Well inside its group, as the parts are the smaller the more sections there are.
    let onto = worked.middle("arrangement=battery");
    worked.drag("arrangement=memory", onto);
    assert_eq!(worked.sizes(), [vec![], vec![1, 1, 2, 11], vec![]]);
}

/// A slider whose first step brings a new row keeps being held, and what was there isn't made invisible for it.
#[test]
fn a_slider_goes_on_while_rows_come() {
    let text = r#"{"arrangement":{"left":[["workspaces"]],"middle":[["clock"]],"right":[["cpu"]]},"bar":{"outerMarginLeft":0,"outerMarginRight":0}}"#;
    let mut worked = Worked::new(text, Shown::default());
    worked.panel.turn_to("layout").unwrap();
    let name = "bar.outerMarginRight";
    let far = worked.middle(name).1 - HEIGHT as i32 / 2;
    worked.input(Input::Wheel((-far as f32 / 0.75) as i32));
    let there = |worked: &Worked| {
        let report = worked.panel.report();
        report["places"].get("bar.keepMiddleCentered").is_some()
    };
    let [x, y, width, height] = worked.place(name);
    let y = y + height / 2;
    assert!(!there(&worked));
    worked.input(Input::Down(x + 2, y));
    let mut last = 0.0;
    for step in 1..=20 {
        worked.input(Input::Move(x + 2 + step * (width - 20) / 20, y));
        let now = worked.settings().bar.outer_margin_right;
        assert!(now >= last, "it was let go of at {step}");
        last = now;
    }
    assert!(last > 150.0 && there(&worked), "{last}");
    worked.input(Input::Up(x + width - 18, y));
    worked.input(Input::Move(x + 2, y));
    assert_eq!(worked.settings().bar.outer_margin_right, last);
}

/// The clock and the media section are joined and separated with the right button, which is said once they're neighbours.
#[test]
fn the_clock_and_the_music_are_joined_with_the_right_button() {
    let mut worked = Worked::new(
        r#"{"arrangement":{"left":null,"middle":[["clock"],["media"]],"right":null}}"#,
        Shown::default(),
    );
    worked.panel.turn_to("sections").unwrap();
    let said = |worked: &Worked| worked.panel.said().map(|(text, _)| text);
    let right = |worked: &mut Worked, name: &str| {
        let (x, y) = worked.middle(name);
        worked.input(Input::Right(x, y))
    };
    assert!(right(&mut worked, "arrangement=clock").is_empty() && said(&worked).is_none());
    let onto = worked.middle("arrangement=clock");
    assert_eq!(worked.drag("arrangement=media", onto), ["arrangement"]);
    assert!(!worked.settings().pairs().is_empty());
    assert!(
        said(&worked)
            .unwrap()
            .starts_with("Right-click the clock or the music")
    );
    for on in [true, false] {
        for name in ["arrangement=clock", "arrangement=media"] {
            if worked.settings().joined().is_some() != on {
                assert_eq!(right(&mut worked, name), ["media.joinClock"]);
                assert_eq!(worked.settings().joined().is_some(), on);
            }
        }
    }
    let (x, y) = worked.middle("arrangement=clock");
    worked.input(Input::Move(x, y));
    assert!(said(&worked).unwrap().contains("join it with the music"));
    // On anything else it does nothing.
    assert!(right(&mut worked, "arrangement=volume").is_empty());
}

/// Joined they have a pill behind them, and go everywhere together by either of them, until they're separated.
#[test]
fn a_joined_clock_and_music_are_dragged_as_one() {
    let media = media();
    let mut worked = Worked::new(
        r#"{"media":{"joinClock":true},"arrangement":{"left":null,"middle":[["workspaces","clock","media","volume"]],"right":[["network","cpu","memory","disk","battery","weather","keyboard","tray","limits","power","gear"]]}}"#,
        Shown::default(),
    );
    worked.panel.turn_to("sections").unwrap();
    let pill = |worked: &Worked| worked.panel.page.map.as_ref().unwrap().pill();
    // From the start of the first to the end of the second, wherever they are.
    let fits = |worked: &Worked| {
        let map = worked.panel.page.map.as_ref().unwrap();
        let (x, width) = map.pill().unwrap();
        let of = |item| {
            let parts = map.parts();
            parts.iter().find(|part| part.0 == item).unwrap().1
        };
        assert!((x - of(clock()).min(of(media))).abs() < 1.0);
        let apart = (of(clock()) - of(media)).abs();
        assert!(
            width > apart * 1.5 && width < apart * 3.0,
            "{width} {apart}"
        );
    };
    fits(&worked);
    for (name, onto, order) in [
        (
            "arrangement=media",
            "arrangement=workspaces",
            [clock(), media, workspaces(), volume()],
        ),
        (
            "arrangement=clock",
            "arrangement=volume",
            [workspaces(), volume(), clock(), media],
        ),
    ] {
        let [x, y, width, height] = worked.place(onto);
        // By its middle, as it's held at one of its two.
        let grabbed = worked.middle(name).0;
        let pair =
            (worked.middle("arrangement=clock").0 + worked.middle("arrangement=media").0) / 2;
        let edge = if order[0] == clock() {
            x - 1
        } else {
            x + width + 1
        };
        let to = (edge + grabbed - pair, y + height / 2);
        assert_eq!(worked.drag(name, to), ["arrangement"]);
        assert_eq!(worked.bar()[..4], order);
        fits(&worked);
    }
    // Nothing gets between them.
    let between = {
        let [x, y, width, height] = worked.place("arrangement=clock");
        (x + width, y + height / 2)
    };
    worked.drag("arrangement=workspaces", between);
    assert!(worked.settings().joined().is_some());
    fits(&worked);
    // The pill stays in the hand with them.
    let (x, y) = worked.middle("arrangement=clock");
    worked.input(Input::Down(x, y));
    worked.input(Input::Move(x - 60, y + 5));
    let held = pill(&worked).unwrap().0;
    worked.input(Input::Move(x - 70, y + 5));
    assert!((held - pill(&worked).unwrap().0 - 10.0).abs() < 1.0);
    worked.input(Input::Lost);
    fits(&worked);
    // The clock can't be hidden, so they go back together.
    let text = worked.text.clone();
    let box_ = worked.middle("hidden.sections");
    assert!(worked.drag("arrangement=media", box_).is_empty());
    assert_eq!(worked.text, text);
    fits(&worked);
    // A click still picks the one that's under it.
    worked.click("arrangement=clock");
    assert_eq!(worked.panel.picked, clock());
    worked.click("arrangement=media");
    assert_eq!(worked.panel.picked, media);
    // Separated they go alone.
    let (x, y) = worked.middle("arrangement=media");
    assert_eq!(worked.input(Input::Right(x, y)), ["media.joinClock"]);
    assert!(pill(&worked).is_none());
    let [x, y, _, height] = worked.place("arrangement=workspaces");
    worked.drag("arrangement=media", (x - 1, y + height / 2));
    assert!(worked.settings().pairs().is_empty());
}

/// While a colour is dragged the setting follows, and the window itself is made again just once, when it's let go.
#[test]
fn a_dragged_colour_makes_the_window_again_once() {
    let mut worked = Worked::new("", Shown::default());
    worked.panel.turn_to("appearance").unwrap();
    worked.click("theme.colors=accent");
    let [x, y, width, height] = worked.place("colour.field");
    let drawn = |worked: &Worked| worked.panel.frame.root.clone();
    let (before, start) = (drawn(&worked), worked.settings().theme.colors.clone());
    let changed = worked.input(Input::Down(x + 5, y + height / 2));
    assert_eq!(changed, ["theme.colors.accent"]);
    let mut last = start;
    for x in (x + 30..x + width - 5).step_by(30) {
        assert_eq!(
            worked.input(Input::Move(x, y + height / 2)),
            ["theme.colors.accent"]
        );
        let now = worked.settings().theme.colors.clone();
        assert!(now != last && drawn(&worked) == before);
        last = now;
    }
    worked.input(Input::Up(x + width - 5, y + height / 2));
    // As the program does after anything.
    worked.show(&worked.text.clone());
    let after = drawn(&worked);
    assert!(after != before && worked.settings().theme.colors == last);
    worked.show(&worked.text.clone());
    assert!(drawn(&worked) == after);
}

/// A colour that was changed is one theme's, the dark or the light one, and only that theme's gets taken away again.
#[test]
fn a_changed_colour_stays_with_its_theme() {
    let red = r##""colors":{"nord":{"accent":"#ff0000"}}"##;
    let with = |theme: &str| format!(r#"{{"theme":{{{theme},{red}}}}}"#);
    let kept = |worked: &Worked| worked.settings().theme.colors["nord"]["accent"] == "#ff0000";

    // Another theme has nothing to take away.
    let mut worked = Worked::new(&with(r#""preset":"dracula""#), Shown::default());
    worked.panel.turn_to("appearance").unwrap();
    worked.click("theme.colors=accent");
    assert_eq!(worked.click("colour.hex=clear"), [""; 0]);
    assert_eq!(worked.click("colors.reset"), [""; 0]);
    assert!(kept(&worked));
}

#[test]
fn the_other_side_of_a_theme_has_colours_of_its_own() {
    let red = r##""colors":{"nord":{"accent":"#ff0000"}}"##;
    let with = |theme: &str| format!(r#"{{"theme":{{{theme},{red}}}}}"#);
    let kept = |worked: &Worked| worked.settings().theme.colors["nord"]["accent"] == "#ff0000";

    // With something light behind, the light side is seen and what's changed is its own.
    let base = Shown {
        light: Some(true),
        ..Shown::default()
    };
    let mut worked = Worked::new(&with(r#""preset":"nord","adaptive":true"#), base);
    worked.panel.turn_to("appearance").unwrap();
    worked.click("theme.colors=accent");
    assert_eq!(worked.click("colour.hex=clear"), [""; 0]);
    let [x, y, width, height] = worked.place("colour.field");
    worked.input(Input::Down(x + width / 2, y + height / 2));
    worked.input(Input::Up(x + width / 2, y + height / 2));
    assert!(worked.settings().theme.colors["nord-light"].contains_key("accent"));
    assert!(kept(&worked));
    assert_eq!(worked.click("colour.hex=clear"), ["theme.colors"]);
    assert!(!worked.settings().theme.colors.contains_key("nord-light"));
    assert!(kept(&worked));

    // All of that theme's at once.
    worked.input(Input::Down(x + width / 2, y + height / 2));
    worked.input(Input::Up(x + width / 2, y + height / 2));
    assert_eq!(worked.click("colors.reset"), ["theme.colors"]);
    assert!(!worked.settings().theme.colors.contains_key("nord-light"));
    assert!(kept(&worked));
}

/// The settings button is only hidden after a yes, which says how to get here without it.
#[test]
fn hiding_the_settings_button_is_asked_about() {
    let mut worked = Worked::new("", Shown::default());
    worked.panel.turn_to("sections").unwrap();
    let into = worked.middle("hidden.sections");
    assert!(worked.drag("arrangement=gear", into).is_empty());
    let said = |worked: &Worked| {
        let spoken = worked.panel.spoken().into_iter();
        spoken
            .map(|(node, ..)| node.name)
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert!(said(&worked).contains("right-clicking anywhere on the bar"));
    assert_eq!(worked.click("question=keep"), [""; 0]);
    assert!(!worked.settings().is_hidden(Item::Gear));
    worked.drag("arrangement=gear", into);
    assert_eq!(worked.click("question=hide"), ["sections.gear"]);
    assert!(worked.settings().is_hidden(Item::Gear));
}

/// Parts go between the bar and the box of hidden ones, by the pointer, keys and a screen reader.
#[test]
fn parts_are_hidden_and_shown() {
    let mut worked = Worked::new(r#"{"sections":{"network":true}}"#, Shown::default());
    worked.panel.turn_to("sections").unwrap();
    let there = |worked: &Worked| {
        let mut hidden = worked.settings().in_the_box();
        hidden.retain(|item| known().contains(item));
        (worked.bar(), hidden)
    };
    let (bar, hidden) = there(&worked);
    assert_eq!(
        hidden,
        [
            named("disk"),
            Item::named("keyboard").unwrap(),
            named("tray")
        ]
    );
    assert!(bar.len() == 12 && !bar.contains(&named("disk")) && !bar.contains(&named("tray")));

    // Into the box, where it lights up on the way, and back to another place.
    let box_at = worked.middle("hidden.sections");
    assert_eq!(
        worked.drag("arrangement=network", box_at),
        ["sections.network"]
    );
    assert_eq!(
        there(&worked).1,
        [
            network(),
            named("disk"),
            Item::named("keyboard").unwrap(),
            named("tray")
        ]
    );
    assert!(!worked.bar().contains(&network()));
    let [x, y, ..] = worked.place("arrangement=clock");
    let changed = worked.drag("hidden.sections=network", (x - 3, y + 9));
    assert_eq!(changed, ["arrangement", "sections.network"]);
    let bar = worked.bar();
    let at = bar.iter().position(|item| *item == clock()).unwrap();
    assert_eq!(bar[at - 1], network(), "{bar:?}");
    assert_eq!(form::value(worked.settings(), "sections.network"), true);
    // The others kept their places, hidden or not.
    let mut order = worked.settings().arrangement.groups().concat();
    let mut before = Settings::default().arrangement.groups().concat();
    order.retain(|item| known().contains(item));
    before.retain(|item| known().contains(item));
    order.retain(|item| *item != network());
    before.retain(|item| *item != network());
    assert_eq!(order, before);
    // Something else that changes meanwhile waits until it's let go.
    let (x, y) = worked.middle("arrangement=power");
    worked.input(Input::Down(x, y));
    worked.input(Input::Move(x - 60, y));
    worked.base.idle = vec![(named("battery"), "this PC has none".into())];
    let shown = worked.panel.shown.clone();
    let new = Shown {
        idle: worked.base.idle.clone(),
        ..shown.clone()
    };
    worked.panel.update(new.clone()).unwrap();
    assert!(worked.panel.drag.is_some() && worked.panel.shown == shown);
    worked.input(Input::Lost);
    worked.panel.update(new.clone()).unwrap();
    assert!(worked.panel.shown == new);
    // Dropped anywhere else it stays hidden, and the clock can't be.
    assert!(worked.drag("hidden.sections=disk", (300, 600)).is_empty());
    assert!(worked.drag("arrangement=clock", box_at).is_empty());
    assert_eq!(
        there(&worked).1,
        [
            named("disk"),
            Item::named("keyboard").unwrap(),
            named("tray")
        ]
    );
    // A click shows the settings of one, also in the box.
    worked.click("hidden.sections=disk");
    assert_eq!(worked.panel.picked, named("disk"));
    worked.place("disk.mountPoint");

    // By keys: the last one of the bar goes, and comes back from the box.
    worked.click("arrangement=power");
    worked.press(VK_TAB, "");
    worked.press(VK_TAB, "");
    assert_eq!(worked.press(VK_DELETE, ""), ["sections.power"]);
    worked.press(VK_TAB, "");
    let power = Item::named("power").unwrap();
    assert_eq!(worked.panel.picked, power);
    assert_eq!(
        worked.panel.focus,
        Some(Target::Option(1, 3 + others().count()))
    );
    assert_eq!(worked.press(VK_RETURN, ""), ["sections.power"]);
    let back = |pair: &[Item]| pair == [power, Item::Gear];
    assert!(worked.bar().windows(2).any(back));
    // The next one before it has the focus then.
    assert_eq!(
        worked.panel.focus,
        Some(Target::Option(1, 2 + others().count()))
    );
    worked.press(VK_LEFT, "");
    assert_eq!(worked.panel.picked, Item::named("keyboard").unwrap());

    // By a screen reader, until there's none, which it says.
    // The others come first, to leave the box as it was when this was written.
    for item in others() {
        let name = serde_json::json!(item);
        let path = format!("sections.{}", name.as_str().unwrap()).leak();
        worked.text = Settings::edit(&worked.text, path, true.into()).unwrap();
        worked.show(&worked.text.clone());
    }
    worked.panel.focus = Some(Target::Option(1, 1));
    for item in ["disk", "keyboard", "tray"] {
        let id = format!("hidden.sections={item}");
        let spoken = worked.panel.spoken();
        let (node, ..) = spoken.iter().find(|(node, ..)| node.id == id).unwrap();
        assert!(node.name.starts_with("Hidden: ") && node.name.ends_with(", show it"));
        let shown = worked.input(Input::Wish(id, Wish::Press));
        // That one takes over a part of Windows, so it's asked about first.
        if item == "tray" {
            assert!(shown.is_empty() && worked.panel.question.is_some());
            let yes = Input::Wish("question=show".into(), Wish::Press);
            assert_eq!(worked.input(yes), ["sections.tray"]);
        }
    }
    assert!(there(&worked).1.is_empty() && worked.bar().len() == known().len());
    assert!(matches!(worked.panel.focus, Some(Target::Row(0))));
    let [_, _, _, height] = worked.place("hidden.sections");
    assert!(height >= 36);
}

/// Whichever way the workspaces are hidden, it's asked first, and only a yes does it.
#[test]
fn hiding_the_workspaces_is_asked_first() {
    let mut worked = Worked::new(r#"{"keys":{"clickThrough":"F9"}}"#, Shown::default());
    worked.panel.turn_to("sections").unwrap();
    let asked = |worked: &Worked| worked.panel.report()["question"].is_string();
    let hidden = |worked: &Worked| worked.settings().is_hidden(workspaces());
    let into = worked.middle("hidden.sections");
    let part = "arrangement=workspaces";
    let press = |id: &str| Input::Wish(id.into(), Wish::Press);

    // Dragged, and kept in every way there is.
    let bar = worked.bar();
    let ways: [fn(&mut Worked) -> Vec<&'static str>; 5] = [
        |worked| worked.press(VK_ESCAPE, ""),
        // The keyboard starts on that button.
        |worked| worked.press(VK_RETURN, ""),
        |worked| {
            let (x, y) = worked.middle("question=keep");
            worked.input(Input::Down(x, y));
            worked.input(Input::Up(x, y))
        },
        // Beside it.
        |worked| {
            worked.input(Input::Down(20, 300));
            worked.input(Input::Up(20, 300))
        },
        |worked| worked.press(VK_TAB, "ctrl"),
    ];
    for (number, keep) in ways.into_iter().enumerate() {
        assert!(worked.drag(part, into).is_empty());
        assert!(asked(&worked) && !hidden(&worked), "{number}");
        assert_eq!(worked.bar(), bar);
        assert!(keep(&mut worked).is_empty(), "{number}");
        assert!(!asked(&worked) && !hidden(&worked), "{number}");
        worked.panel.turn_to("sections").unwrap();
        assert_eq!(worked.bar(), bar);
    }

    // A screen reader hears nothing but the question, starting with what the keyboard is on.
    worked.drag(part, into);
    let spoken = worked.panel.spoken();
    let ids: Vec<_> = spoken.iter().map(|(node, ..)| &node.id[..]).collect();
    assert_eq!(ids, ["question", "question=hide", "question=keep"]);
    let name = &spoken[2].0.name;
    assert!(name.contains("click-through icon") && name.contains("F9") && name.ends_with("Keep"));
    assert_eq!(
        worked.panel.question_focus().as_deref(),
        Some("question=keep")
    );
    // Other colours meanwhile don't answer it, and nothing under it can be used.
    let text = worked.text.replace("}}", r#"},"theme":{"preset":"nord"}}"#);
    worked.show(&text);
    let (x, y) = worked.middle(part);
    worked.input(Input::Move(x, y));
    assert!(asked(&worked) && worked.panel.hover.is_none());
    assert_eq!(
        worked.input(press("question=hide")),
        ["sections.workspaces"]
    );
    assert!(hidden(&worked) && !asked(&worked));
    // Back at once, as it always shows.
    worked.click("hidden.sections=workspaces");
    assert_eq!(
        worked.input(press("hidden.sections=workspaces")),
        ["sections.workspaces"]
    );
    assert!(worked.settings().sections.of_widget("workspaces"));

    // By a key on the map.
    worked.click(part);
    worked.press(VK_TAB, "");
    worked.press(VK_TAB, "");
    assert!(worked.press(VK_DELETE, "").is_empty() && asked(&worked));
    worked.press(VK_LEFT, "");
    assert_eq!(worked.press(VK_SPACE, ""), ["sections.workspaces"]);
    assert!(hidden(&worked));
    // What's hidden already isn't asked about again.
    assert!(worked.press(VK_ESCAPE, "").is_empty() && !asked(&worked));
}

/// However the tray is turned on, it's asked first what that takes over. Turning it off never asks.
#[test]
fn showing_the_tray_is_asked_first() {
    let mut worked = Worked::new("", Shown::default());
    worked.panel.turn_to("sections").unwrap();
    let asked = |worked: &Worked| worked.panel.report()["question"].clone();
    let hidden = |worked: &Worked| worked.settings().is_hidden(Item::named("tray").unwrap());
    // Dragged out of the box, where it goes back to meanwhile.
    let to = worked.middle("arrangement=clock");
    assert!(worked.drag("hidden.sections=tray", to).is_empty());
    let text = asked(&worked);
    let text = text.as_str().unwrap();
    assert!(
        text.starts_with("Show the tray?") && text.contains("taskbar"),
        "{text}"
    );
    let spoken = worked.panel.spoken();
    let ids: Vec<_> = spoken.iter().map(|(node, ..)| &node.id[..]).collect();
    assert_eq!(ids, ["question", "question=show", "question=keep"]);
    // The keyboard is on no.
    assert!(worked.press(VK_RETURN, "").is_empty());
    assert!(hidden(&worked) && asked(&worked).is_null());
    worked.drag("hidden.sections=tray", to);
    assert_eq!(
        worked.input(Input::Wish("question=show".into(), Wish::Press)),
        ["arrangement", "sections.tray"]
    );
    assert!(!hidden(&worked) && asked(&worked).is_null());
    assert!(worked.bar().contains(&Item::named("tray").unwrap()));
    // Off again it isn't asked about.
    let into = worked.middle("hidden.sections");
    assert_eq!(worked.drag("arrangement=tray", into), ["sections.tray"]);
    assert!(hidden(&worked) && asked(&worked).is_null());
    // One that can't work says why, and isn't even asked about.
    worked.base.hints = vec![Hint {
        path: "sections.tray",
        text: "Not while Quartz runs as administrator.".into(),
        off: true,
    }];
    worked.show("");
    assert!(worked.drag("hidden.sections=tray", to).is_empty() && asked(&worked).is_null());

    // Starting with Windows isn't in the file, and shows what Windows says.
    worked.panel.turn_to("config").unwrap();
    let groups = pages().iter().flat_map(|page| page.groups);
    let mut rows = groups.flat_map(|group| group.rows);
    let row = rows.find(|row| row.path == form::STARTUP).unwrap();
    let value = |worked: &Worked| worked.panel.shown.value(row);
    assert_eq!(value(&worked), false);
    let ask = {
        let (x, y) = worked.middle(form::STARTUP);
        worked.panel.input(Input::Down(x, y)).unwrap();
        worked.panel.input(Input::Up(x, y)).unwrap()
    };
    assert!(matches!(ask, Some(Ask::Set(form::STARTUP, value)) if value == true));
    worked.base.startup = true;
    worked.show("");
    assert_eq!(value(&worked), true);
}

/// One that can't be changed says why, and nothing changes it. A part with nothing to show says so too.
#[test]
fn what_cannot_be_used_says_why() {
    let hint = |off| Hint {
        path: "liveWindowSizes",
        text: "Not in this GlazeWM.\nIt needs more.".into(),
        off,
    };
    let base = Shown {
        hints: vec![hint(true)],
        idle: vec![(named("battery"), "this PC has none".into())],
        ..Shown::default()
    };
    let mut worked = Worked::new(r#"{"autoTiling":true}"#, base);
    worked.panel.turn_to("tiling").unwrap();
    let node = |worked: &Worked| {
        let mut spoken = worked.panel.spoken().into_iter().map(|(node, ..)| node);
        spoken.find(|node| node.id == "liveWindowSizes").unwrap()
    };
    let greyed = |worked: &Worked| worked.panel.report()["greyed"].clone();
    assert_eq!(greyed(&worked), json!(["liveWindowSizes"]));
    assert!(worked.click("liveWindowSizes").is_empty());
    let said = |worked: &Worked| worked.panel.said().map(|(text, _)| text);
    let (x, y) = worked.middle("liveWindowSizes");
    worked.input(Input::Move(x - 300, y));
    assert_eq!(said(&worked).unwrap(), hint(true).text);
    worked.input(Input::Leave);
    assert_eq!(said(&worked), None);
    let there = node(&worked);
    assert!(
        there.off
            && there
                .name
                .ends_with("unavailable: Not in this GlazeWM. It needs more.")
    );
    worked.input(Input::Wish("liveWindowSizes".into(), Wish::Focus));
    assert!(said(&worked).is_some());
    for key in [VK_SPACE, VK_LEFT, VK_RIGHT, VK_RETURN] {
        assert!(worked.press(key, "").is_empty());
    }
    assert!(
        worked
            .input(Input::Wish("liveWindowSizes".into(), Wish::Press))
            .is_empty()
    );
    // What was set stays, and it can be changed as soon as it can be used.
    assert_eq!(
        worked.settings().live_window_sizes,
        Settings::default().live_window_sizes
    );
    worked.base.hints = vec![hint(false)];
    worked.show(r#"{"autoTiling":true}"#);
    assert_eq!(greyed(&worked), json!([]));
    assert!(!node(&worked).off);
    assert_eq!(worked.click("liveWindowSizes"), ["liveWindowSizes"]);

    worked.panel.turn_to("sections").unwrap();
    let (x, y) = worked.middle("arrangement=battery");
    worked.input(Input::Move(x, y));
    assert_eq!(said(&worked).unwrap(), "Battery: this PC has none");
    assert!(worked.bar().contains(&named("battery")));
}

/// Pinning is explained over everything the first time, and then a middle click on the map pins, or P.
#[test]
fn a_middle_click_pins_to_the_center_after_it_was_explained() {
    let start = r#"{"arrangement":{"left":[["workspaces"]],"middle":[["clock"],["media"],["volume"]],"right":null}}"#;
    let explain = Shown {
        explain: true,
        ..Shown::default()
    };
    let mut worked = Worked::new(start, explain);
    worked.panel.turn_to("sections").unwrap();
    let report = |worked: &Worked, what: &str| worked.panel.report()[what].clone();
    let middle = |worked: &mut Worked, name: &str| {
        let (x, y) = worked.middle(name);
        worked.input(Input::Middle(x, y))
    };
    assert_eq!(report(&worked, "tutorial"), true);
    // Nothing else is done while it shows, and the first click only ends it.
    assert!(worked.press(VK_TAB, "ctrl").is_empty());
    assert!(middle(&mut worked, "arrangement=clock").is_empty());
    assert_eq!(report(&worked, "tutorial"), false);
    assert_eq!(report(&worked, "pin"), Value::Null);

    for (name, pin) in [("clock", "clock"), ("volume", "volume")] {
        let changed = middle(&mut worked, &format!("arrangement={name}"));
        assert_eq!(changed, ["bar.pinToCenter"]);
        assert_eq!(report(&worked, "pin"), pin);
    }
    assert_eq!(
        middle(&mut worked, "arrangement=volume"),
        ["bar.pinToCenter"]
    );
    assert_eq!(report(&worked, "pin"), Value::Null);
    assert!(middle(&mut worked, "arrangement=workspaces").is_empty());
    let said = worked.panel.said().unwrap().0;
    assert!(said.contains("center"), "{said}");

    worked.click("arrangement=media");
    worked.input(Input::Wish("arrangement=media".into(), Wish::Focus));
    assert_eq!(worked.press(VK_P, ""), ["bar.pinToCenter"]);
    assert_eq!(report(&worked, "pin"), "media");
}

/// Two that are joined are pinned as one, by either of them.
#[test]
fn what_is_joined_has_one_pin() {
    let start = r#"{"media":{"joinClock":true},"arrangement":{"left":null,"middle":[["clock","media"],["volume"]],"right":null}}"#;
    let mut worked = Worked::new(start, Shown::default());
    worked.panel.turn_to("sections").unwrap();
    let middle = |worked: &mut Worked, name: &str| {
        let (x, y) = worked.middle(name);
        worked.input(Input::Middle(x, y))
    };
    assert_eq!(
        middle(&mut worked, "arrangement=media"),
        ["bar.pinToCenter"]
    );
    assert_eq!(worked.panel.report()["pin"], "clock");
    assert_eq!(
        middle(&mut worked, "arrangement=clock"),
        ["bar.pinToCenter"]
    );
    assert_eq!(worked.panel.report()["pin"], Value::Null);
}
