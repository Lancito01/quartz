//! What it shows and does as Quartz runs it, and its file. Nothing of this PC is read, and nothing sounds.

use crate::widgets::clock::code::{Clock, home::store, is_own, make, pill};
use crate::widgets::clock::code::home::{Key, Phase, Pill};
use quartz_widget::{
    Combo, Done, Drain, Face, Host, Input, Item, Keeps, Line, News, Nudge, Outside, Room, Symbol, Widget,
    flyout::{Part, Sheet},
    json::json,
    net::Net,
};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

/// With a folder of its own for the file.
struct Pretending {
    folder: PathBuf,
    said: Mutex<Vec<String>>,
}

impl Outside for Pretending {
    fn post(&self, _: News) {}
    fn log(&self, text: &str) {
        self.said.lock().unwrap().push(text.into());
    }
    fn kept(&self) -> Option<String> {
        None
    }
    fn keep(&self, _: Option<&str>) -> Result<(), String> {
        unimplemented!("it writes its file by itself")
    }
    fn net(&self) -> Arc<dyn Net> {
        unimplemented!("it uses none")
    }
    fn kept_at(&self) -> Option<PathBuf> {
        Some(self.folder.join("home.json"))
    }
}

impl Drop for Pretending {
    fn drop(&mut self) {
        _ = std::fs::remove_dir_all(&self.folder);
    }
}

impl Pretending {
    fn new(name: &str, file: &str) -> Arc<Self> {
        let folder = std::env::temp_dir().join(format!("quartz-clock-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let of = Self { folder, said: Mutex::default() };
        of.write(file);
        Arc::new(of)
    }

    fn write(&self, text: &str) {
        std::fs::write(self.kept_at().unwrap(), text).unwrap();
    }

    fn text(&self) -> String {
        std::fs::read_to_string(self.kept_at().unwrap()).unwrap()
    }

    fn start(self: &Arc<Self>) -> Clock {
        let mut clock = make(Host::new(Item::default(), false, self.clone()));
        clock.options(&json!({"home.todo": true, "home.timer": true, "home.focus": true}));
        clock.wanted(true, false);
        clock
    }
}

fn line(clock: &Clock) -> Line {
    match clock.face() {
        Some(Face::Line(line)) => *line,
        other => panic!("{other:?}"),
    }
}

fn sheet(clock: &Clock) -> Sheet {
    clock.sheet_on(Room { rem: 14.0, width: 2000.0, cards: &[] })
}

fn part(clock: &Clock, id: &str) -> Part {
    sheet(clock).find(id).unwrap_or_else(|| panic!("no {id}")).clone()
}

fn press(clock: &mut Clock, key: u16, ctrl: bool, on: Option<&Part>) -> Done {
    clock.input(Input::Press { combo: Combo { ctrl, key, ..Combo::default() }, on })
}

fn letters(clock: &mut Clock, text: &str, on: Option<&Part>) -> Done {
    clock.input(Input::Letters { text, on, all: false })
}

fn todos(clock: &Clock) -> Vec<&str> {
    clock.state.open().map(|todo| todo.text.as_str()).collect()
}

const ENTER: u16 = 0x0d;
const LIST: &str = r#"{"todos": [{"id": 1, "text": "one"}, {"id": 2, "text": "two"}]}"#;

#[test]
fn what_runs_has_its_own_sign() {
    let of = |key, paused| Pill {
        key,
        title: "Tea".into(),
        left: Some("1:00".into()),
        widest: "00:00".into(),
        share: 0.5,
        paused,
        lit: false,
    };
    let sign = |key, phase, paused| pill(of(key, paused), phase).symbol;
    assert_eq!(sign(Key::Timer(1), Some(Phase::Work), false), Symbol::Timer);
    assert_eq!(sign(Key::Event(1), None, false), Symbol::Clock);
    assert_eq!(sign(Key::Focus, Some(Phase::Work), false), Symbol::Target);
    assert_eq!(sign(Key::Focus, Some(Phase::LongBreak), false), Symbol::Cup);
    assert_eq!(sign(Key::Timer(1), None, true), Symbol::Pause);
    // Each stays its own as long as it runs.
    assert!(pill(of(Key::Timer(1), false), None).key != pill(of(Key::Timer(2), false), None).key);
}

#[test]
fn the_time_is_written_as_the_settings_say() {
    let kept = Pretending::new("face", "");
    let mut clock = kept.start();
    let shown = line(&clock);
    assert!(shown.long.starts_with(&shown.short) && shown.long.len() > shown.short.len());
    assert_eq!((shown.keeps, shown.dots, shown.pill), (Keeps::Auto, [false; 2], None));
    let minute = clock.due().unwrap();
    assert!(minute <= 60_010, "{minute}");
    clock.options(&json!({"showSeconds": true, "use24h": true, "fullDate": false, "dot": "after"}));
    let shown = line(&clock);
    assert_eq!(shown.short.matches(':').count(), 2);
    assert_eq!((shown.keeps, shown.dots), (Keeps::Never, [false, true]));
    assert!(clock.due().unwrap() <= 1010);
    // Nothing goes on for what nobody sees.
    clock.wanted(false, false);
    assert_eq!(clock.due(), None);
}

#[test]
fn a_timer_runs_ends_and_is_lit_until_someone_sees_it() {
    let kept = Pretending::new("timer", "");
    let mut clock = kept.start();
    clock.options(&json!({"home.timer": true, "home.sound": true}));
    clock.input(Input::Command("5m Tea"));
    assert!(!clock.wheels() && line(&clock).pill.unwrap().title == "Tea");
    clock.input(Input::Command("nonsense"));
    clock.input(Input::Command("1s Egg"));
    assert!(clock.wheels() && clock.status()["timers"] == 2);
    clock.input(Input::Wheel(1));
    assert_eq!(line(&clock).pill.unwrap().title, "Tea");
    clock.input(Input::Middle);
    assert!(line(&clock).pill.unwrap().paused);
    std::thread::sleep(std::time::Duration::from_millis(1100));
    clock.input(Input::Due);
    // Nothing pops up for it: the pill says it.
    assert_eq!(clock.owed(), None);
    assert_eq!(clock.status()["sounded"], json!(["Ended"]));
    assert_eq!(clock.status()["lit"], json!(true));
    clock.wanted(true, true);
    assert_eq!(clock.input(Input::Seen), Done::Redraw);
    assert_eq!(clock.input(Input::Seen), Done::Nothing);
    clock.input(Input::Closed);
    assert_eq!(clock.status()["timers"], 1);
}

#[test]
fn the_middle_button_dismisses_what_ended() {
    let kept = Pretending::new("dismiss", "");
    let mut clock = kept.start();
    clock.options(&json!({"home.timer": true, "home.sound": true, "home.border": true}));
    clock.input(Input::Command("5m Tea"));
    // The line around the group runs down with it.
    assert!(matches!(line(&clock).drain, Some(Drain::Until { length: 300_000, .. })));
    clock.input(Input::Command("1s Egg"));
    std::thread::sleep(std::time::Duration::from_millis(1100));
    clock.input(Input::Due);
    assert!(line(&clock).pill.unwrap().lit);
    // It rings until that's dismissed.
    assert_eq!((clock.status()["ringing"].clone(), line(&clock).drain), (json!(true), None));
    clock.input(Input::Middle);
    assert_eq!(clock.status()["ringing"], json!(false));
    // Only the alert: what still runs isn't paused by the same click.
    let pill = line(&clock).pill.unwrap();
    assert_eq!((pill.title.as_str(), pill.paused), ("Tea", false));
    assert_eq!(clock.status()["timers"], 1);
}

#[test]
fn what_runs_can_be_kept_off_the_bar_until_it_is_over() {
    let kept = Pretending::new("quiet", "");
    let mut clock = kept.start();
    clock.options(&json!({"home.timer": true, "home.pill": false, "home.border": true}));
    clock.input(Input::Command("1s Egg"));
    let shown = line(&clock);
    assert!(shown.pill.is_none() && shown.drain.is_some());
    std::thread::sleep(std::time::Duration::from_millis(1100));
    clock.input(Input::Due);
    assert!(line(&clock).pill.unwrap().lit);
}

#[test]
fn the_list_is_typed_in_and_moved() {
    let kept = Pretending::new("typing", LIST);
    let mut clock = kept.start();
    clock.wanted(true, true);
    clock.input(Input::Seen);
    assert_eq!(todos(&clock), ["one", "two"]);
    let (add, title) = (part(&clock, "list add"), part(&clock, "title"));
    // Only where there's something to type in.
    assert_eq!(letters(&mut clock, "x", Some(&title)), Done::Pass);
    assert_eq!(press(&mut clock, ENTER, false, Some(&title)), Done::Pass);
    assert!(!clock.types());
    assert_eq!(letters(&mut clock, "b", Some(&add)), Done::GoTo("list add".into()));
    assert!(clock.types());
    letters(&mut clock, "read", Some(&add));
    assert_eq!(press(&mut clock, u16::from(b'V'), true, Some(&add)), Done::Paste);
    press(&mut clock, u16::from(b'A'), true, Some(&add));
    assert_eq!(press(&mut clock, u16::from(b'X'), true, Some(&add)), Done::Copy("bread".into()));
    // It's only gone once it's in the clipboard.
    assert_eq!(clock.status()["typed"], 5);
    clock.input(Input::Copied);
    assert_eq!(clock.status()["typed"], 0);
    letters(&mut clock, "zero", Some(&add));
    press(&mut clock, ENTER, false, Some(&add));
    assert_eq!(todos(&clock), ["zero", "one", "two"]);
    clock.input(Input::Beside);
    assert!(!clock.types());
    let row = sheet(&clock).parts.iter().find_map(|part| part.of.clone()).unwrap();
    assert_eq!(clock.input(Input::Nudge { key: &row, way: Nudge::Unpin }), Done::GoTo(row.clone()));
    assert_eq!(todos(&clock), ["one", "zero", "two"]);
    let on = part(&clock, &row);
    press(&mut clock, 0x2e, false, Some(&on));
    assert_eq!(todos(&clock), ["one", "two"]);
    press(&mut clock, u16::from(b'Z'), true, None);
    assert_eq!(todos(&clock).len(), 3);
    let read = store::read(&kept.text());
    assert!(read.whole && read.state.open().count() == 3);
}

#[test]
fn months_are_pages_and_what_is_written_is_private() {
    let kept = Pretending::new("pages", LIST);
    let mut clock = kept.start();
    assert!(!clock.ready());
    clock.wanted(true, true);
    assert!(clock.ready());
    let before = sheet(&clock);
    let pages = before.pages.unwrap();
    let day = before.parts.iter().find(|part| part.slides).unwrap();
    assert!(pages.contains(day.rect.x, day.rect.y));
    let title = part(&clock, "title").name;
    clock.input(Input::Page(1));
    assert!(part(&clock, "title").name != title);
    clock.input(Input::Page(0));
    assert_eq!(part(&clock, "title").name, title);
    for (id, own) in [("todo 1", true), ("list deleted", true), ("timer 7", true), ("timer 7 stop", true), ("timer time", false), ("title", false)] {
        assert_eq!(is_own(id), own, "{id}");
    }
}

#[test]
fn a_file_that_others_change_or_break_loses_nothing() {
    let kept = Pretending::new("file", LIST);
    let mut clock = kept.start();
    // Nothing is written before something changes.
    assert_eq!(kept.text(), LIST);
    clock.input(Input::Command("5m"));
    let ours = kept.text();
    kept.write(&ours.replace("\"two\"", "\"three\""));
    clock.input(Input::Kept);
    assert!(todos(&clock).contains(&"three") && clock.status()["timers"] == 1);
    // Half written.
    kept.write("{\"todos\": [");
    clock.input(Input::Kept);
    assert_eq!(todos(&clock).len(), 2);
    clock.input(Input::Command("1m"));
    let wrong = kept.folder.join("home.json.wrong-1");
    assert_eq!(std::fs::read_to_string(wrong).unwrap(), "{\"todos\": [");
    let read = store::read(&kept.text());
    assert_eq!((read.state.open().count(), read.state.timers.len()), (2, 2));
    // What's written there is never logged.
    assert!(!kept.said.lock().unwrap().iter().any(|said| said.contains("three")));
}
