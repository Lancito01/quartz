//! What the bar needs to know from GlazeWM's answers.

use serde::Deserialize;
use serde_json::Value;

/// The events after which the workspaces can look different. Each is only a reason to ask again.
pub const SUBSCRIBE: &str = "sub -e focus_changed focused_container_moved monitor_added monitor_removed monitor_updated \
                             window_managed window_unmanaged workspace_activated workspace_deactivated workspace_updated \
                             tiling_direction_changed binding_modes_changed pause_changed";
/// The mode that neosoft has turned on and off again to switch click-through.
pub const CLICK_THROUGH: &str = "ct";
/// Apart from the others, as only newer versions of GlazeWM know it, and refuse a list with something they don't know.
pub const SUBSCRIBE_SIZES: &str = "sub -e window_resized";

/// Ends a subscription, by its id.
pub fn unsubscribe(id: &str) -> Option<String> {
    is_plain(id).then(|| format!("unsub --id {id}"))
}

pub const QUERY: &str = "query monitors";
/// Asked once, as events tell what comes after.
pub const QUERY_MODES: &str = "query binding-modes";
pub const QUERY_PAUSED: &str = "query paused";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Horizontal,
    Vertical,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    pub id: String,
    pub handle: isize,
    pub has_focus: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Tiling,
    Floating,
    Minimized,
    Fullscreen,
}

/// What's in a workspace, as GlazeWM nests it.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Window(Tile),
    Split(Split),
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Tile {
    pub id: String,
    pub kind: Kind,
    /// Its share of what it's in, from 0 to 1.
    pub share: f64,
    /// In pixels.
    pub width: f64,
    pub height: f64,
    pub has_focus: bool,
    /// Someone is moving or resizing it with the mouse.
    pub dragged: bool,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Split {
    pub id: String,
    pub share: f64,
    pub direction: Option<Direction>,
    /// The ids of the children, starting with the one that had the focus last.
    pub focus_order: Vec<String>,
    pub children: Vec<Node>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Default)]
#[serde(from = "Tree")]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub display_name: Option<String>,
    pub is_displayed: bool,
    pub has_focus: bool,
    /// Where the next window goes, beside the one with the focus or below it.
    pub direction: Option<Direction>,
    /// However deep they are in its splits.
    pub windows: Vec<Window>,
    /// The same with its splits, for tiling and the map.
    pub tree: Split,
    /// In pixels.
    pub width: f64,
    pub height: f64,
}

/// A workspace as GlazeWM gives it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Tree {
    id: String,
    name: String,
    display_name: Option<String>,
    is_displayed: bool,
    has_focus: bool,
    tiling_direction: Option<Direction>,
    #[serde(default)]
    child_focus_order: Vec<String>,
    #[serde(default)]
    width: f64,
    #[serde(default)]
    height: f64,
    children: Vec<Given>,
}

#[derive(Deserialize)]
struct State {
    #[serde(rename = "type", default)]
    kind: Kind,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Given {
    #[serde(rename_all = "camelCase")]
    Window {
        id: String,
        #[serde(default)]
        handle: isize,
        has_focus: bool,
        tiling_size: Option<f64>,
        state: Option<State>,
        #[serde(default)]
        width: f64,
        #[serde(default)]
        height: f64,
        active_drag: Option<serde::de::IgnoredAny>,
    },
    #[serde(rename_all = "camelCase")]
    Split {
        #[serde(default)]
        id: String,
        has_focus: bool,
        tiling_direction: Option<Direction>,
        tiling_size: Option<f64>,
        #[serde(default)]
        child_focus_order: Vec<String>,
        children: Vec<Given>,
    },
    #[serde(other)]
    Other,
}

/// Collects the windows, and gives the direction of the deepest split with the focus.
fn read(
    given: Vec<Given>,
    mut direction: Option<Direction>,
    into: &mut Vec<Window>,
) -> (Option<Direction>, Vec<Node>) {
    let mut nodes = Vec::new();
    for one in given {
        match one {
            Given::Window {
                id,
                handle,
                has_focus,
                tiling_size,
                state,
                width,
                height,
                active_drag,
            } => {
                into.push(Window {
                    id: id.clone(),
                    handle,
                    has_focus,
                });
                nodes.push(Node::Window(Tile {
                    id,
                    kind: state.map_or(Kind::Tiling, |state| state.kind),
                    share: tiling_size.unwrap_or(1.0),
                    width,
                    height,
                    has_focus,
                    dragged: active_drag.is_some(),
                }));
            }
            Given::Split {
                id,
                has_focus,
                tiling_direction,
                tiling_size,
                child_focus_order,
                children,
            } => {
                let (inner, children) = read(children, tiling_direction, into);
                if has_focus {
                    direction = inner;
                }
                nodes.push(Node::Split(Split {
                    id,
                    share: tiling_size.unwrap_or(1.0),
                    direction: tiling_direction,
                    focus_order: child_focus_order,
                    children,
                }));
            }
            Given::Other => {}
        }
    }
    (direction, nodes)
}

impl From<Tree> for Workspace {
    fn from(tree: Tree) -> Self {
        let mut windows = Vec::new();
        let (direction, children) = read(tree.children, tree.tiling_direction, &mut windows);
        Self {
            tree: Split {
                id: tree.id.clone(),
                share: 1.0,
                direction: tree.tiling_direction,
                focus_order: tree.child_focus_order,
                children,
            },
            id: tree.id,
            name: tree.name,
            display_name: tree.display_name,
            is_displayed: tree.is_displayed,
            has_focus: tree.has_focus,
            direction,
            windows,
            width: tree.width,
            height: tree.height,
        }
    }
}

/// Whether it's one word to GlazeWM, which splits on spaces, and no option.
pub(crate) fn is_plain(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('-') && !name.contains(char::is_whitespace)
}

impl Window {
    pub fn focus_command(&self) -> Option<String> {
        is_plain(&self.id).then(|| format!("command focus --container-id {}", self.id))
    }
}

impl Workspace {
    pub fn label(&self) -> &str {
        self.display_name
            .as_deref()
            .filter(|name| !name.is_empty())
            .unwrap_or(&self.name)
    }

    /// The command that shows it. `None` for a name that could be read as something else.
    pub fn focus_command(&self) -> Option<String> {
        is_plain(&self.name).then(|| format!("command focus --workspace {}", self.name))
    }

    /// Which of its windows show in `slots` places, as neosoft picks them: the first ones, with a place left for how many
    /// more there are. The one with the focus is always among them.
    pub fn shown_windows(&self, slots: usize) -> Vec<usize> {
        let count = self.windows.len();
        if count <= slots {
            return (0..count).collect();
        }
        let mut shown: Vec<_> = (0..slots.saturating_sub(1)).collect();
        let focused = self.windows.iter().position(|window| window.has_focus);
        if let Some((last, focused)) = shown.last_mut().zip(focused) {
            *last = focused.max(*last);
        }
        shown
    }
}

/// A set of keys that's on until it's turned off.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mode {
    pub name: String,
    pub display_name: Option<String>,
}

impl Mode {
    pub fn label(&self) -> &str {
        self.display_name
            .as_deref()
            .filter(|name| !name.is_empty())
            .unwrap_or(&self.name)
    }

    pub fn leave_command(&self) -> Option<String> {
        is_plain(&self.name)
            .then(|| format!("command wm-disable-binding-mode --name {}", self.name))
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Monitor {
    /// Like `\\.\DISPLAY1`.
    pub device_name: String,
    /// In pixels.
    #[serde(default)]
    pub width: f64,
    #[serde(default)]
    pub height: f64,
    #[serde(rename = "children")]
    pub workspaces: Vec<Workspace>,
}

/// What an event says beyond that something changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Something else has the focus, by its id.
    Focus(Option<String>),
    /// A window came or went.
    Windows,
    Direction,
    /// Only newer versions of GlazeWM say this.
    Resized,
    Other,
}

#[derive(Debug, PartialEq)]
pub enum Message {
    Monitors(Vec<Monitor>),
    /// Something changed.
    Event(Event),
    /// A command was carried out, or why it wasn't.
    Done(String, Option<String>),
    /// The modes that are on now.
    Modes(Vec<Mode>),
    /// Whether GlazeWM leaves windows alone.
    Paused(bool),
    /// It says when a window is resized from now on, by the id of that subscription, or doesn't know that event.
    Sizes(Option<String>),
    Failed(String),
    Other,
}

pub fn parse(text: &str) -> Result<Message, serde_json::Error> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Envelope {
        message_type: Option<String>,
        client_message: Option<String>,
        error: Option<String>,
        data: Option<Value>,
    }
    #[derive(Deserialize)]
    struct Monitors {
        monitors: Vec<Monitor>,
    }

    let envelope: Envelope = serde_json::from_str(text)?;
    Ok(match envelope {
        Envelope {
            message_type: Some(kind),
            data: Some(mut data),
            ..
        } if kind == "event_subscription" && data["eventType"] == "binding_modes_changed" => {
            Message::Modes(serde_json::from_value(data["newBindingModes"].take())?)
        }
        Envelope {
            message_type: Some(kind),
            data: Some(data),
            ..
        } if kind == "event_subscription" && data["eventType"] == "pause_changed" => {
            Message::Paused(data["isPaused"] == true)
        }
        Envelope {
            message_type: Some(kind),
            data: Some(data),
            ..
        } if kind == "event_subscription" => Message::Event(match data["eventType"].as_str() {
            Some("focus_changed") => {
                let id = data["focusedContainer"]["id"].as_str();
                Event::Focus(id.map(str::to_owned))
            }
            Some("window_managed" | "window_unmanaged") => Event::Windows,
            Some("tiling_direction_changed") => Event::Direction,
            Some("window_resized") => Event::Resized,
            _ => Event::Other,
        }),
        Envelope {
            message_type: Some(kind),
            ..
        } if kind == "event_subscription" => Message::Event(Event::Other),
        Envelope {
            client_message: Some(asked),
            error,
            ..
        } if asked.starts_with("command ") => Message::Done(asked, error),
        Envelope {
            client_message: Some(asked),
            error,
            data,
            ..
        } if asked == SUBSCRIBE_SIZES => Message::Sizes(match error {
            Some(_) => None,
            None => {
                let id = data.and_then(|data| Some(data["subscriptionId"].as_str()?.to_owned()));
                Some(id.unwrap_or_default())
            }
        }),
        Envelope {
            error: Some(error), ..
        } => Message::Failed(error),
        Envelope {
            client_message: Some(asked),
            data: Some(data),
            ..
        } if asked == QUERY => {
            Message::Monitors(serde_json::from_value::<Monitors>(data)?.monitors)
        }
        Envelope {
            client_message: Some(asked),
            data: Some(mut data),
            ..
        } if asked == QUERY_MODES => {
            Message::Modes(serde_json::from_value(data["bindingModes"].take())?)
        }
        Envelope {
            client_message: Some(asked),
            data: Some(data),
            ..
        } if asked == QUERY_PAUSED => Message::Paused(data == true),
        _ => Message::Other,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = r#"{"messageType":"client_response","clientMessage":"query monitors","error":null,"success":true,
        "data":{"monitors":[{"type":"monitor","deviceName":"\\\\.\\DISPLAY1","extra":1,"children":[
          {"type":"workspace","id":"a","name":"1","displayName":null,"isDisplayed":true,"hasFocus":true,"tilingDirection":"horizontal","children":[
            {"type":"window","id":"w1","handle":17,"hasFocus":false,"title":"x"},
            {"type":"split","hasFocus":true,"tilingDirection":"vertical","children":[
              {"type":"window","id":"w2","handle":18,"hasFocus":true}]},
            {"type":"split","hasFocus":false,"tilingDirection":"horizontal","children":[{"type":"window","id":"w3","handle":19,"hasFocus":false}]},
            {"type":"something else"}]},
          {"type":"workspace","id":"b","name":"2","displayName":"web","isDisplayed":false,"hasFocus":false,"children":[]}]}]}}"#;

    #[test]
    fn reads_workspaces() {
        let Message::Monitors(monitors) = parse(ANSWER).unwrap() else {
            panic!()
        };
        assert_eq!(monitors[0].device_name, r"\\.\DISPLAY1");
        let [one, two] = &monitors[0].workspaces[..] else {
            panic!()
        };
        assert!(one.is_displayed && one.label() == "1");
        let handles: Vec<_> = one.windows.iter().map(|window| window.handle).collect();
        assert_eq!(handles, [17, 18, 19]);
        assert!(one.windows[1].has_focus);
        assert!(!two.is_displayed && two.windows.is_empty() && two.label() == "web");
        let tile = |id: &str, share| {
            Node::Window(Tile {
                id: id.into(),
                share,
                has_focus: id == "w2",
                ..Tile::default()
            })
        };
        assert_eq!(one.tree.children[0], tile("w1", 1.0));
        let Node::Split(split) = &one.tree.children[1] else {
            panic!()
        };
        assert_eq!(
            (split.direction, &split.children[..]),
            (Some(Direction::Vertical), &[tile("w2", 1.0)][..])
        );
        // Of the split with the focus, and of the workspace without one.
        assert_eq!(
            [one, two].map(|w| w.direction),
            [Some(Direction::Vertical), None]
        );
        assert_eq!(
            one.windows[0].focus_command().unwrap(),
            "command focus --container-id w1"
        );
        assert_eq!(two.focus_command().unwrap(), "command focus --workspace 2");
    }

    #[test]
    fn events_and_errors() {
        assert_eq!(
            parse(r#"{"messageType":"event_subscription","data":{"eventType":"focus_changed"}}"#)
                .unwrap(),
            Message::Event(Event::Focus(None))
        );
        let event = |data: &str| {
            parse(&format!(
                r#"{{"messageType":"event_subscription","data":{{"eventType":{data}}}}}"#
            ))
            .unwrap()
        };
        for (data, wanted) in [
            (
                r#""focus_changed","focusedContainer":{"id":"w1"}"#,
                Event::Focus(Some("w1".into())),
            ),
            (r#""window_unmanaged","unmanagedId":"w1""#, Event::Windows),
            (r#""tiling_direction_changed""#, Event::Direction),
            (r#""window_resized""#, Event::Resized),
            (r#""focused_container_moved""#, Event::Other),
        ] {
            assert_eq!(event(data), Message::Event(wanted));
        }
        let done = r#"{"messageType":"client_response","clientMessage":"command --id a move --direction left","error":"gone","data":null,"success":false}"#;
        assert_eq!(
            parse(done).unwrap(),
            Message::Done(
                "command --id a move --direction left".into(),
                Some("gone".into())
            )
        );
        let modes = |modes: &str| {
            parse(&format!(
                r#"{{"messageType":"event_subscription","data":{{"eventType":"binding_modes_changed","newBindingModes":[{modes}]}}}}"#
            ))
            .unwrap()
        };
        let Message::Modes(on) = modes(r#"{"name":"ct","displayName":null,"keybindings":[]}"#)
        else {
            panic!()
        };
        assert_eq!((on.len(), on[0].label()), (1, CLICK_THROUGH));
        assert_eq!(modes(""), Message::Modes(Vec::new()));
        let answer = |asked: &str, data: &str| {
            parse(&format!(
                r#"{{"messageType":"client_response","clientMessage":"{asked}","data":{data},"error":null,"success":true}}"#
            ))
            .unwrap()
        };
        let Message::Modes(on) = answer(
            QUERY_MODES,
            r#"{"bindingModes":[{"name":"resize","displayName":"Resize"}]}"#,
        ) else {
            panic!()
        };
        assert_eq!(on[0].label(), "Resize");
        assert_eq!(
            on[0].leave_command().unwrap(),
            "command wm-disable-binding-mode --name resize"
        );
        assert_eq!(answer(QUERY_PAUSED, "true"), Message::Paused(true));
        assert_eq!(answer(QUERY_PAUSED, "false"), Message::Paused(false));
        let paused = r#"{"messageType":"event_subscription","data":{"eventType":"pause_changed","isPaused":true}}"#;
        assert_eq!(parse(paused).unwrap(), Message::Paused(true));
        let failed = r#"{"messageType":"client_response","clientMessage":"nope","error":"bad","data":null,"success":false}"#;
        assert_eq!(parse(failed).unwrap(), Message::Failed("bad".into()));
        assert_eq!(
            parse(
                r#"{"messageType":"client_response","clientMessage":"sub","data":{},"error":null}"#
            )
            .unwrap(),
            Message::Other
        );
        assert!(parse("not json").is_err());
    }

    #[test]
    fn it_says_whether_it_knows_of_resizes() {
        let new = r#"{"messageType":"client_response","clientMessage":"sub -e window_resized","data":{"subscriptionId":"1-a"},"error":null,"success":true}"#;
        assert_eq!(parse(new).unwrap(), Message::Sizes(Some("1-a".into())));
        let old = r#"{"messageType":"client_response","clientMessage":"sub -e window_resized","data":null,"error":"error: invalid value 'window_resized'","success":false}"#;
        assert_eq!(parse(old).unwrap(), Message::Sizes(None));
        assert_eq!(unsubscribe("1-a").unwrap(), "unsub --id 1-a");
        assert!(unsubscribe("").is_none() && unsubscribe("1 --x").is_none());
    }

    #[test]
    fn a_name_cannot_become_another_command() {
        let mut workspace = Workspace {
            id: String::new(),
            name: "a --wm-exit".into(),
            display_name: None,
            is_displayed: false,
            has_focus: false,
            ..Workspace::default()
        };
        assert_eq!(workspace.focus_command(), None);
        workspace.name = "--next".into();
        assert_eq!(workspace.focus_command(), None);
    }

    #[test]
    fn a_few_windows_stand_for_many() {
        let with = |count: usize, focused: Option<usize>| Workspace {
            id: String::new(),
            name: "1".into(),
            display_name: None,
            is_displayed: true,
            has_focus: true,
            windows: (0..count)
                .map(|index| Window {
                    id: index.to_string(),
                    handle: 0,
                    has_focus: Some(index) == focused,
                })
                .collect(),
            ..Workspace::default()
        };
        assert_eq!(with(4, None).shown_windows(4), [0, 1, 2, 3]);
        assert_eq!(with(5, None).shown_windows(4), [0, 1, 2]);
        assert_eq!(with(5, Some(1)).shown_windows(4), [0, 1, 2]);
        assert_eq!(with(9, Some(7)).shown_windows(4), [0, 1, 7]);
        assert_eq!(with(9, Some(7)).shown_windows(100).len(), 9);
        assert!(with(0, None).shown_windows(4).is_empty());
    }
}
