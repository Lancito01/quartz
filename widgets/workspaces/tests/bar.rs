use super::super::code::{Workspaces, color, make};
use quartz_widget::{
    Face, Host, Input, Item, Outside, Request, Tabs, Widget,
    json::{Value, json},
    private::desk::{Bar, Desk, Map, Mode, Monitor, Window, Workspace},
    tabs::{Says, Style},
};
use std::sync::{Arc, Mutex};

/// Writes down what GlazeWM is told.
#[derive(Default)]
struct Line(Mutex<Vec<String>>);

impl Outside for Line {
    fn post(&self, _: quartz_widget::News) {}
    fn log(&self, _: &str) {}
    fn kept(&self) -> Option<String> {
        None
    }
    fn keep(&self, _: Option<&str>) -> Result<(), String> {
        Ok(())
    }
    fn net(&self) -> Arc<dyn quartz_widget::net::Net> {
        unimplemented!()
    }
    fn ask(&self, request: Request) {
        match request {
            Request::Manage(command) => self.0.lock().unwrap().push(command),
            other => panic!("{other:?}"),
        }
    }
}

fn space(name: &str, shown: bool, windows: &[&str]) -> Workspace {
    let window = |id: &&str| Window { id: (*id).into(), handle: 7, has_focus: *id == "w2" };
    Workspace {
        id: format!("id-{name}"),
        name: name.into(),
        is_displayed: shown,
        has_focus: shown,
        windows: windows.iter().map(window).collect(),
        ..Workspace::default()
    }
}

/// `2` shows on the first monitor, with two windows, and `web` on the second.
fn desk() -> Desk {
    let monitor = |name: &str, workspaces| Monitor {
        device_name: name.into(),
        width: 1920.0,
        height: 1080.0,
        workspaces,
    };
    Desk {
        connected: true,
        monitors: vec![
            monitor("A", vec![space("1", false, &[]), space("2", true, &["w1", "w2"]), space("3", false, &["w3"])]),
            monitor("B", vec![space("web", true, &[])]),
        ],
        modes: vec![Mode { name: "resize".into(), display_name: Some("Resizing".into()) }],
        paused: true,
    }
}

fn with(options: Value, desk: Desk) -> (Workspaces, Arc<Line>) {
    let line = Arc::new(Line::default());
    let mut widget = make(Host::new(Item::named("workspaces").unwrap(), false, line.clone()));
    widget.options(&options);
    widget.desk(&Arc::new(desk));
    (widget, line)
}

fn on(widget: &Workspaces, monitor: &str, through: bool) -> Option<Tabs> {
    let map = |space: &Workspace| Map { focused: Some(space.name.clone()), ..Map::default() };
    match widget.face_on(&Bar { monitor, through, map: &map })? {
        Face::Tabs(tabs) => Some(*tabs),
        other => panic!("{other:?}"),
    }
}

fn notes(tabs: &Tabs) -> Vec<&str> {
    tabs.notes.iter().map(|note| &*note.key).collect()
}

#[test]
fn the_colour_follows_the_number_in_the_name() {
    assert_eq!(color("1", 9), "ws-1");
    assert_eq!(color("7", 0), "ws-2");
    assert_eq!(color("web 5b", 0), "ws-5");
    assert_eq!(color("10", 0), "ws-5");
    assert_eq!(color("0", 2), "ws-5");
    // Without one its place decides.
    assert_eq!((color("web", 0), color("web", 6)), ("ws-1", "ws-2"));
}

#[test]
fn each_monitor_has_its_own() {
    let (widget, _) = with(json!({}), desk());
    assert!(widget.face().is_none() && !widget.is_partial());
    let first = on(&widget, "a", false).unwrap();
    let tabs: Vec<_> = first.tabs.iter().map(|tab| (&*tab.label, tab.current, tab.dim)).collect();
    assert_eq!(tabs, [("1", false, true), ("2", true, false), ("3", false, false)]);
    assert_eq!((first.style, first.thin), (Style::String, None));
    assert_eq!(first.map.as_ref().unwrap().focused.as_deref(), Some("2"));
    assert_eq!(notes(&first), ["paused", "mode resize"]);
    assert_eq!(first.notes[1].says, Says::Words("Resizing".into()));
    let windows: Vec<_> = first.windows.iter().map(|one| (&*one.key, one.handle, one.focused)).collect();
    assert_eq!(windows, [("w1", 7, false), ("w2", 7, true)]);
    let second = on(&widget, "B", false).unwrap();
    assert!(second.tabs.len() == 1 && second.windows.is_empty());
    // One GlazeWM doesn't know.
    assert!(on(&widget, "C", false).is_none());
}

#[test]
fn every_piece_can_be_off() {
    let off = json!({"showNames": false, "showIcons": false, "showLayout": false, "showPaused": false});
    let (mut widget, _) = with(off, Desk { modes: Vec::new(), ..desk() });
    assert!(on(&widget, "A", false).is_none());
    assert!(widget.idle().contains("numbers and names are off"));
    // Clicks that go through are said even then.
    assert_eq!(notes(&on(&widget, "A", true).unwrap()), ["through"]);
    widget.options(&json!({"showNames": false}));
    let rest = on(&widget, "A", false).unwrap();
    assert!(rest.tabs.is_empty() && rest.map.is_some() && rest.windows.len() == 2);
    widget.options(&json!({"dimEmpty": false}));
    assert!(on(&widget, "A", false).unwrap().tabs.iter().all(|tab| !tab.dim));
}

#[test]
fn the_buttons_are_narrow_while_clicks_go_through() {
    for (wanted, thin) in [(json!("auto"), None), (json!(true), Some(true)), (json!(false), Some(false))] {
        let (widget, _) = with(json!({"thinButtons": wanted, "style": "solid"}), desk());
        let usual = on(&widget, "A", false).unwrap();
        assert_eq!((usual.style, usual.thin), (Style::Solid, thin));
        assert_eq!(on(&widget, "A", true).unwrap().thin, Some(true));
    }
}

#[test]
fn without_glazewm_only_the_sign_is_left() {
    let (widget, _) = with(json!({}), Desk::default());
    assert!(on(&widget, "A", false).is_none() && widget.is_partial());
    assert_eq!(widget.idle(), "GlazeWM can't be reached");
    let left = on(&widget, "A", true).unwrap();
    assert!(left.tabs.is_empty() && left.notes.len() == 1 && left.notes[0].stays);
}

#[test]
fn clicks_and_the_wheel_go_to_glazewm() {
    let (mut widget, line) = with(json!({}), desk());
    let mut told = |input| {
        widget.input(input);
        std::mem::take(&mut *line.0.lock().unwrap())
    };
    assert_eq!(told(Input::Tab("id-3")), ["command focus --workspace 3"]);
    assert_eq!(told(Input::Tab("mode resize")), ["command wm-disable-binding-mode --name resize"]);
    assert_eq!(told(Input::Window("w1")), ["command focus --container-id w1"]);
    assert!(told(Input::Tab("gone")).is_empty() && told(Input::Window("gone")).is_empty());
    assert_eq!(told(Input::Turn { on: "A", steps: 1 }), ["command focus --workspace 1"]);
    assert_eq!(told(Input::Turn { on: "A", steps: -5 }), ["command focus --workspace 3"]);
    // It stops at either end.
    assert!(told(Input::Turn { on: "B", steps: 1 }).is_empty());
    assert!(told(Input::Turn { on: "C", steps: 1 }).is_empty());

    let (mut widget, line) = with(json!({"clickToFocus": false, "scrollToSwitch": false}), desk());
    widget.input(Input::Window("w1"));
    assert!(line.0.lock().unwrap().is_empty() && !widget.wheels());
}
