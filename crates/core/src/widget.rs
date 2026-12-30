//! What a widget says of itself before any of its code runs (`widget.json`), and what it shows on the bar. The built-in ones
//! are in `widgets\` beside the crates, and `build.rs` finds them.

use crate::settings::THEIRS;
use crate::{
    color::Rgb,
    flyout::Ink,
    form::{Unit, chosen},
    given,
    line::Line,
    tabs::Tabs,
    track::Track,
};
use serde_json::Value;
use std::{borrow::Cow, sync::LazyLock};

/// A part of an icon, on a grid of 24.
#[derive(Clone, Copy, Debug)]
pub enum Stroke {
    Line(&'static [(f32, f32)]),
    /// Left, top, right, bottom, and how round its corners are.
    Box(f32, f32, f32, f32, f32),
    /// Middle, radius, and the angles it goes between, in degrees clockwise from the right.
    Arc(f32, f32, f32, f32, f32),
}

/// An icon that isn't one of Quartz's own. Two are the same if they're the same one.
#[derive(Clone, Copy, Debug)]
pub struct Drawn(pub &'static [Stroke]);

impl PartialEq for Drawn {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.0, other.0)
    }
}

impl Eq for Drawn {}

/// What shows on the bar.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Face {
    /// A ring around the widget's icon, with a number under it while the pointer is there.
    Ring {
        /// Of the ring and the icon, or a quiet one of the theme.
        color: Option<Rgb>,
        /// How much of the ring there is, from 0 to 100, and the number that's said of it.
        percent: u8,
        number: u8,
    },
    /// A few words, in the theme's colour of the widget's name if it has one.
    Words { text: String },
    /// A button with the widget's icon, which gives way under a press. While something's coming, a ring with that much of
    /// the wait that's left.
    Button { ring: Option<u8> },
    /// A picture as large as a ring, without one, and a number under it while the pointer is there. It gives way under a
    /// press. In the ink of the texts unless another is named, and while `alert` it stays the picture under the pointer.
    Bare {
        symbol: Symbol,
        number: u8,
        ink: Ink,
        alert: bool,
    },
    /// A picture and a few words beside it.
    Label {
        symbol: Symbol,
        text: String,
        ink: Ink,
    },
    /// A ring as [`Face::Ring`]'s, in a colour of the theme by its name in the file, like `accent`. With `alert` it keeps
    /// that colour where the rest is in the ink of the texts. `symbol` takes the place of the widget's icon.
    Gauge {
        color: Cow<'static, str>,
        percent: u8,
        alert: bool,
        symbol: Option<Symbol>,
    },
    /// Several small rings side by side, each around its own picture.
    Rings(Vec<Ringed>),
    /// A few numbers side by side, with their signs in the theme's colour of the widget's name if it has one. Each has
    /// room for the widest number and unit, `room`, so that nothing moves as they change.
    Figures {
        room: (String, String),
        figures: Vec<Figure>,
    },
    /// Small pictures side by side, each to be clicked by itself, and after them what opens the flyout. Their pictures come
    /// from `Widget::pictures`, so only a built-in one has any.
    Icons { icons: Vec<Mini> },
    /// What's playing, with a cover behind it, controls and how far it is.
    Track(Box<Track>),
    /// A row of names with one that's there, to go to another by a click or the wheel, and signs, words, a map of windows and
    /// their icons beside it.
    Tabs(Box<Tabs>),
    /// A few words with more while there's room, dots, signs and a pill for what runs.
    Line(Box<Line>),
}

/// One of several small pictures on the bar.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Mini {
    /// What the widget knows it by.
    pub key: String,
    /// What its picture is known by. Another picture has another name.
    pub picture: Option<String>,
}

/// How an icon is clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Left,
    /// The second of two, after a `Left` for the first.
    Double,
    Right,
    Middle,
    /// The same by keyboard as the left button, and as the right one.
    Key,
    Menu,
    /// The pointer has come.
    Hover,
}

impl Click {
    pub fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Double => "double",
            Self::Right => "right",
            Self::Middle => "middle",
            Self::Key => "key",
            Self::Menu => "menu",
            Self::Hover => "hover",
        }
    }
}

/// An icon or a row moved by keys: a place further on or back, or to the other list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nudge {
    On,
    Back,
    Pin,
    Unpin,
}

/// What's asked before a widget's section is shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Confirm {
    pub title: &'static str,
    pub text: &'static str,
    pub yes: &'static str,
    pub no: &'static str,
}

/// One ring of several.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Ringed {
    pub symbol: Symbol,
    /// How much of the ring there is, from 0 to 100, and the number that's said of it.
    pub percent: u8,
    pub number: u8,
    /// Whether it stands out, and not just a quiet one of the theme.
    pub alert: bool,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Figure {
    pub symbol: Symbol,
    pub number: String,
    pub unit: String,
    /// Half seen, as for hardly anything.
    pub dim: bool,
}

/// A picture of Quartz's own that's drawn in one colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Symbol {
    /// The sky, by day or by night.
    Sky(Sky, bool),
    /// Four points, as programs that think are marked.
    Spark,
    /// Where commands are typed.
    Prompt,
    Gauge,
    Charging,
    Up,
    Down,
    /// A speaker with so many waves, up to 2, and a crossed one.
    Speaker(u8),
    SpeakerOff,
    /// A pointer that's crossed out: clicks go through.
    NoPointer,
    Pause,
    Microphone,
    Camera,
    Timer,
    Clock,
    Cup,
    Target,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Sky {
    Clear,
    Cloudy,
    LightRain,
    HeavyRain,
    Snow,
    Thunder,
}

/// A row of its own on the Sections page. `key` is its name in the file, under the widget's.
#[derive(Debug)]
pub struct Choice {
    pub label: &'static str,
    pub note: &'static str,
    pub kind: Kind,
    /// Other settings of the widget and what each can be for this row to be there, as it does nothing otherwise.
    pub when: &'static [(&'static str, Vec<Value>)],
    /// Over the rows it's among, if not with the first ones.
    pub under: Option<&'static str>,
}

/// What the icon of a program is known by on a flyout, by the name Windows has for the program.
pub fn program(name: &str) -> String {
    format!("{PROGRAM}{name}")
}

pub const PROGRAM: &str = "program ";

/// That a widget's section can be one piece with another one beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Joins {
    /// The other section.
    pub with: &'static str,
    /// Where it's set whether they are, which is a switch of the widget's own. Its row is only there while they're beside
    /// each other.
    pub path: &'static str,
    /// What the widget is in a sentence, like `music`.
    pub called: &'static str,
}

/// What a text can be, besides empty.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Takes {
    #[default]
    Anything,
    /// A whole path of a file.
    File,
    /// One that only this PC or `https` leads to.
    Address,
    /// Any number of such addresses and whole paths, with `;` between them.
    Sources,
}

#[derive(Debug)]
pub enum Kind {
    Text {
        key: &'static str,
        hint: &'static str,
        takes: Takes,
    },
    Toggle {
        key: &'static str,
        on: bool,
    },
    /// A drive of this PC, like `C:\\`.
    Drive {
        key: &'static str,
        usual: &'static str,
    },
    /// Values as they're in the file, and their names. The first is the usual one, unless another is named. `true` and
    /// `false` are no texts there.
    Pick {
        key: &'static str,
        of: &'static [(&'static str, &'static str)],
        usual: &'static str,
    },
    /// Of a `unit` of `"seconds"`, `"minutes"`, `"points"`, `"KiB/s"` or a plain count. The settings window goes from `min` to
    /// `max`, and the file may have from `least` up to `limit`.
    Number {
        key: &'static str,
        usual: f64,
        min: f64,
        max: f64,
        step: f64,
        unit: Unit,
        least: f64,
        limit: f64,
    },
    /// `id` is what the widget hears, and `says` the widest thing the button can say.
    Button {
        id: &'static str,
        says: &'static str,
    },
    /// Texts in an order, which have no row: they're set by dragging. `path` is that of a built-in one.
    List {
        key: &'static str,
        path: &'static str,
        label: &'static str,
    },
}

impl Kind {
    /// Its name in the file and what's there without one.
    pub fn setting(&self) -> Option<(&'static str, Value)> {
        match *self {
            Self::Text { key, .. } => Some((key, Value::from(""))),
            Self::Toggle { key, on } => Some((key, on.into())),
            Self::Drive { key, usual } => Some((key, usual.into())),
            Self::Pick { key, usual, .. } => Some((key, chosen(usual))),
            Self::Number { key, usual, .. } => Some((key, usual.into())),
            Self::Button { .. } => None,
            Self::List { key, .. } => Some((key, Value::Array(Vec::new()))),
        }
    }

    /// Why a text isn't what this one takes, if that can be said.
    pub fn wrong(&self, value: &Value) -> Option<&'static str> {
        let Self::Text { takes, .. } = self else {
            return None;
        };
        let text = value.as_str()?;
        match takes {
            Takes::Anything => None,
            Takes::File => given::path(text).err(),
            Takes::Address => given::address(text).err(),
            Takes::Sources => given::sources(text).err(),
        }
    }

    /// Whether this can be its value.
    pub fn takes(&self, value: &Value) -> bool {
        match self {
            Self::Text { .. } => {
                value.as_str().is_some_and(|text| text.len() <= 1000) && self.wrong(value).is_none()
            }
            Self::Toggle { .. } => value.is_boolean(),
            Self::Drive { .. } => value.is_string(),
            Self::Pick { of, .. } => of.iter().any(|one| *value == chosen(one.0)),
            Self::Number { least, limit, .. } => value
                .as_f64()
                .is_some_and(|number| (*least..=*limit).contains(&number)),
            Self::Button { .. } => false,
            Self::List { .. } => value
                .as_array()
                .is_some_and(|all| all.iter().all(Value::is_string)),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Spec {
    /// The folder's name, and that of its settings.
    pub name: &'static str,
    pub title: &'static str,
    /// Over its settings, if not the title.
    pub heading: &'static str,
    /// What its flyout is called, if it has one.
    pub flyout: Option<&'static str>,
    /// Whether it has something on the flyout of one that takes the cards of others.
    pub card: bool,
    /// The section it can be one piece with.
    pub joins: Option<Joins>,
    pub icon: Drawn,
    /// The section it stands after at first, and gives way after when there's no room.
    pub after: &'static str,
    /// The section it gives way after, if not the one it stands after, or `last`.
    pub gives_way: &'static str,
    /// Whether it's in a group of its own at the start of the bar at first, before the clock's.
    pub first: bool,
    /// Whether it shows something else on the bar of each monitor. Only for a built-in one.
    pub per_monitor: bool,
    /// Whether it has the sign that clicks go through the bar. It's said what goes with it before it's hidden.
    pub through: bool,
    /// Whether it stays at the end of the bar, before the settings button: others that come go before it.
    pub last: bool,
    /// Whether it's only there to be clicked, and so hidden while clicks go through the bar.
    pub clicks: bool,
    /// Whether it's always on the bar and can't be hidden. Only for a built-in one.
    pub always: bool,
    /// Whether its flyout leaves the focus to other programs, unless a key opened it or someone types in it. Only for a
    /// built-in one.
    pub leaves_focus: bool,
    /// The name of the file it keeps things in, without `.json`, if not its own. Only for a built-in one, which had it before.
    pub keeps: Option<&'static str>,
    /// Whether it's on the bar before anyone has said. A new one waits in the box of hidden parts, to be dragged where it's
    /// wanted, so only a built-in one that was there before can say otherwise, with `onBar`.
    pub on_at_first: bool,
    /// Whether it shows several icons on the bar.
    pub icons: bool,
    /// What's asked before it's shown.
    pub confirm: Option<Confirm>,
    /// What an import says showing it does, for one that takes over a part of Windows.
    pub takes: Option<&'static str>,
    /// Whether it was on the bar, or in the box, before it was a widget: then a file that doesn't place it gets it beside
    /// its neighbour, and not with the new ones at the end. Only for a built-in one.
    pub was_there: bool,
    /// Where it's kept whether it's on the bar, `sections.<name>`.
    pub show_path: &'static str,
    /// The rows of its settings.
    pub options: &'static [Choice],
    /// What it has to be allowed to do, if it isn't built in.
    pub permissions: &'static [Permission],
    /// Set for one the owner has dropped in.
    pub user: Option<User>,
}

/// What a widget of the owner's may ask for. Each is enforced by Windows, or done by Quartz for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    Internet,
    HomeNetwork,
}

impl Permission {
    pub const ALL: [Self; 2] = [Self::Internet, Self::HomeNetwork];

    /// As it's in `widget.json`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Internet => "internet",
            Self::HomeNetwork => "home-network",
        }
    }

    pub fn shown_as(self) -> &'static str {
        match self {
            Self::Internet => "Connect to the internet",
            Self::HomeNetwork => "Talk to devices on your network",
        }
    }
}

/// Of one that was dropped in.
#[derive(Clone, Debug, PartialEq)]
pub struct User {
    /// The file's name, like `hue.dll`.
    pub file: &'static str,
    /// SHA-256 of the file, in hex.
    pub hash: &'static str,
    pub state: State,
}

/// Where one that was dropped in stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// The owner hasn't said.
    Waiting,
    Allowed,
    Denied,
    /// It crashed or hung twice, and is off until it's asked to try again.
    Broken,
    /// It can't run at all, and why.
    Unfit(&'static str),
}

/// The interface between Quartz and a widget's DLL.
pub const ABI: u32 = 1;

fn keep(text: &str) -> &'static str {
    text.to_owned().leak()
}

fn text(value: &Value, key: &str) -> Result<&'static str, String> {
    value[key]
        .as_str()
        .map(keep)
        .ok_or(format!("\"{key}\" has to be a text"))
}

fn stroke(value: &Value) -> Option<Stroke> {
    let kind = value[0].as_str()?;
    let all = value.as_array()?.iter().skip(1);
    let numbers: Vec<f32> = all
        .map(|one| one.as_f64().map(|one| one as f32))
        .collect::<Option<_>>()?;
    match (kind, &numbers[..]) {
        ("line", all) if all.len() >= 4 && all.len() % 2 == 0 => {
            let points: Vec<_> = all.chunks(2).map(|pair| (pair[0], pair[1])).collect();
            Some(Stroke::Line(points.leak()))
        }
        ("box", &[a, b, c, d, e]) => Some(Stroke::Box(a, b, c, d, e)),
        ("arc", &[a, b, c, d, e]) => Some(Stroke::Arc(a, b, c, d, e)),
        _ => None,
    }
}

/// Like `{ "bars": true, "style": ["pill", "off"] }`.
fn when(value: &Value) -> Option<Vec<(&'static str, Vec<Value>)>> {
    if value.is_null() {
        return Some(Vec::new());
    }
    let one = |(key, of): (&String, &Value)| {
        let of = of.as_array().cloned().unwrap_or_else(|| vec![of.clone()]);
        (keep(key), of)
    };
    Some(value.as_object()?.iter().map(one).collect())
}

fn choice(value: &Value) -> Result<Choice, String> {
    let number = |key: &str| {
        value[key]
            .as_f64()
            .ok_or(format!("\"{key}\" has to be a number"))
    };
    let kind = if value["text"].is_string() {
        let hint = keep(value["hint"].as_str().unwrap_or(""));
        let takes = match value["takes"].as_str() {
            None => Takes::Anything,
            Some("file") => Takes::File,
            Some("address") => Takes::Address,
            Some("sources") => Takes::Sources,
            Some(_) => return Err("a text takes a file, an address or sources".into()),
        };
        Kind::Text {
            key: text(value, "text")?,
            hint,
            takes,
        }
    } else if value["drive"].is_string() {
        Kind::Drive {
            key: text(value, "drive")?,
            usual: text(value, "usual")?,
        }
    } else if value["toggle"].is_string() {
        Kind::Toggle {
            key: text(value, "toggle")?,
            on: value["on"] == true,
        }
    } else if value["pick"].is_string() {
        let of = value["of"].as_array().ok_or("\"of\" has to be a list")?;
        let named = |value: &Value| match value {
            Value::Bool(on) => Some(if *on { "true" } else { "false" }),
            value => value.as_str().map(keep),
        };
        let of: Option<Vec<_>> = of
            .iter()
            .map(|one| Some((named(&one[0])?, keep(one[1].as_str()?))))
            .collect();
        let of = of.ok_or("each of \"of\" is a value and its name")?;
        let usual = match named(&value["usual"]) {
            Some(usual) => {
                of.iter()
                    .find(|one| one.0 == usual)
                    .ok_or("\"usual\" has to be one of them")?
                    .0
            }
            None => of.first().map_or("", |one| one.0),
        };
        Kind::Pick {
            key: text(value, "pick")?,
            of: of.leak(),
            usual,
        }
    } else if value["number"].is_string() {
        Kind::Number {
            key: text(value, "number")?,
            usual: number("usual")?,
            min: number("min")?,
            max: number("max")?,
            step: number("step")?,
            unit: match value["unit"].as_str() {
                Some("seconds") => Unit::Seconds,
                Some("minutes") => Unit::Minutes,
                Some("points") => Unit::Points,
                Some("KiB/s") => Unit::KibPerSecond,
                _ => Unit::Count,
            },
            least: value["least"].as_f64().map_or_else(|| number("min"), Ok)?,
            limit: value["limit"].as_f64().map_or_else(|| number("max"), Ok)?,
        }
    } else if value["button"].is_string() {
        Kind::Button {
            id: text(value, "button")?,
            says: text(value, "says")?,
        }
    } else if value["list"].is_string() {
        Kind::List {
            key: text(value, "list")?,
            path: "",
            label: text(value, "label")?,
        }
    } else {
        return Err("a row is a text, toggle, pick, number, drive or button".into());
    };
    Ok(Choice {
        label: text(value, "label")?,
        note: keep(value["note"].as_str().unwrap_or("")),
        kind,
        when: when(&value["when"])
            .ok_or("\"when\" has settings, and what each can be")?
            .leak(),
        under: None,
    })
}

impl Spec {
    /// Where a setting of its own is, in `config.json`. A key with a dot says all of it, as for a built-in one with settings
    /// under a name they had before.
    pub fn path(&self, key: &str) -> String {
        match self.user {
            _ if key.contains('.') => key.into(),
            Some(_) => format!("widgets.{}.{key}", self.name),
            None => format!("{}.{key}", self.name),
        }
    }

    /// One the owner has dropped in, with what's in the `widget.json` inside it.
    pub fn read_user(name: &str, file: &str, user: User) -> Result<Self, String> {
        let value: Value = serde_json::from_str(file).map_err(|error| error.to_string())?;
        if value["abi"] != ABI {
            return Err(format!(
                "it isn't made for this Quartz: \"abi\" has to be {ABI}"
            ));
        }
        // Files of Quartz's own beside what a widget keeps, and names of its settings.
        let own = [
            "config",
            "home",
            "status",
            "skin",
            "glass",
            "bar",
            "theme",
            "sections",
            "arrangement",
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
            "tray",
            "limits",
            "power",
            "gear",
            "tiling",
            "updates",
            "performance",
            "keys",
            "widgets",
            "approved",
            "kept",
        ];
        if own.contains(&name) {
            return Err("Quartz has that name for itself".into());
        }
        let mut spec = Self::read(name, file)?;
        if spec
            .options
            .iter()
            .filter_map(|one| one.kind.setting())
            .any(|(key, _)| key.contains('.'))
        {
            return Err("a setting's name can't have a dot".into());
        }
        spec.user = Some(user);
        (spec.always, spec.leaves_focus, spec.keeps) = (false, false, None);
        spec.on_at_first = false;
        spec.was_there = false;
        // Nor is it given what's on each monitor, or has a sign of Quartz's.
        (spec.first, spec.per_monitor, spec.through) = (false, false, false);
        // Its settings are elsewhere.
        if let Some(joins) = &mut spec.joins {
            joins.path = format!("{THEIRS}.{}", joins.path).leak();
        }
        Ok(spec)
    }

    pub fn read(name: &str, file: &str) -> Result<Self, String> {
        if !crate::registry::plain(name) {
            return Err("its folder's name takes small letters, digits and hyphens".into());
        }
        let value: Value = serde_json::from_str(file).map_err(|error| error.to_string())?;
        let icon = value["icon"]
            .as_array()
            .ok_or("\"icon\" has to be a list")?;
        let icon: Option<Vec<_>> = icon.iter().map(stroke).collect();
        let options = match value.get("options") {
            Some(options) => {
                let read = |options: &Value| -> Result<Vec<Choice>, String> {
                    let rows = options["rows"]
                        .as_array()
                        .ok_or("\"rows\" has to be a list")?;
                    rows.iter().map(choice).collect()
                };
                let mut rows = read(options)?;
                if let Some(more) = options.get("more") {
                    let under = Some(text(more, "heading")?);
                    rows.extend(read(more)?.into_iter().map(|row| Choice { under, ..row }));
                }
                for row in &mut rows {
                    if let Kind::List { key, path, .. } = &mut row.kind {
                        *path = format!("{name}.{key}").leak();
                    }
                }
                &*rows.leak()
            }
            None => &[],
        };
        let permissions = match value.get("permissions") {
            None => Vec::new(),
            Some(all) => {
                let all = all.as_array().ok_or("\"permissions\" has to be a list")?;
                let one = |given: &Value| {
                    let found = Permission::ALL.into_iter().find(|one| given == one.name());
                    found.ok_or(format!("Quartz has no permission {given}"))
                };
                all.iter().map(one).collect::<Result<_, _>>()?
            }
        };
        let confirm = match value.get("confirm") {
            None => None,
            Some(ask) => Some(Confirm {
                title: text(ask, "title")?,
                text: text(ask, "text")?,
                yes: text(ask, "yes")?,
                no: text(ask, "no")?,
            }),
        };
        let joins = match value.get("joins") {
            None => None,
            Some(joins) => {
                let setting = text(joins, "setting")?;
                if !options
                    .iter()
                    .any(|one| matches!(one.kind, Kind::Toggle { key, .. } if key == setting))
                {
                    return Err("\"setting\" of \"joins\" has to be a toggle".into());
                }
                Some(Joins {
                    with: text(joins, "with")?,
                    path: format!("{name}.{setting}").leak(),
                    called: text(joins, "called")?,
                })
            }
        };
        Ok(Self {
            card: value["card"] == true,
            joins,
            icons: value["icons"] == true,
            was_there: value["wasThere"] == true,
            confirm,
            takes: value["takes"].as_str().map(keep),
            permissions: permissions.leak(),
            user: None,
            name: keep(name),
            title: text(&value, "title")?,
            heading: keep(
                value["heading"]
                    .as_str()
                    .or(value["title"].as_str())
                    .unwrap_or_default(),
            ),
            flyout: value["flyout"].as_str().map(keep),
            icon: Drawn(icon.ok_or("a stroke of \"icon\" isn't one")?.leak()),
            after: keep(value["after"].as_str().unwrap_or("limits")),
            gives_way: keep(
                value["givesWay"]
                    .as_str()
                    .or(value["after"].as_str())
                    .unwrap_or("limits"),
            ),
            on_at_first: value["onBar"] == true,
            first: value["first"] == true,
            per_monitor: value["perMonitor"] == true,
            through: value["saysThrough"] == true,
            last: value["last"] == true,
            clicks: value["clicks"] == true,
            always: value["always"] == true,
            leaves_focus: value["leavesFocus"] == true,
            keeps: value["keeps"].as_str().map(keep),
            show_path: format!("sections.{name}").leak(),
            options,
        })
    }
}

const MANIFESTS: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/manifests.rs"));

/// Every widget there is. A built-in one with a mistake in its file stops the program at once, so a test says so first.
pub static ALL: LazyLock<Vec<Spec>> = LazyLock::new(|| {
    let read = |(name, file): &(&str, &str)| {
        Spec::read(name, file).unwrap_or_else(|why| panic!("widgets\\{name}\\widget.json: {why}"))
    };
    MANIFESTS.iter().map(read).collect()
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_built_in_one_reads() {
        for spec in ALL.iter() {
            assert!(
                !spec.title.is_empty() && !spec.icon.0.is_empty(),
                "{}",
                spec.name
            );
        }
    }

    #[test]
    fn only_known_permissions_and_free_names() {
        let file = r#"{"title":"A","icon":[],"permissions":["home-network"]}"#;
        assert_eq!(
            Spec::read("a", file).unwrap().permissions,
            [Permission::HomeNetwork]
        );
        let file = r#"{"title":"A","icon":[],"permissions":["your-files"]}"#;
        assert!(Spec::read("a", file).unwrap_err().contains("permission"));
        let user = User {
            file: "a.dll",
            hash: "0",
            state: State::Waiting,
        };
        let file = r#"{"title":"A","icon":[],"abi":1}"#;
        assert!(
            Spec::read_user("media", file, user)
                .unwrap_err()
                .contains("itself")
        );
    }

    #[test]
    fn a_new_one_waits_to_be_dragged_onto_the_bar() {
        let file = r#"{"title":"A","icon":[],"abi":1,"onBar":true}"#;
        assert!(Spec::read("a", file).unwrap().on_at_first);
        assert!(
            !Spec::read("a", r#"{"title":"A","icon":[]}"#)
                .unwrap()
                .on_at_first
        );
        let user = User {
            file: "a.dll",
            hash: "0",
            state: State::Allowed,
        };
        assert!(!Spec::read_user("a", file, user).unwrap().on_at_first);
    }

    #[test]
    fn a_mistake_in_a_file_is_said() {
        let file = r#"{"title":"A","icon":[["line",1,2,3,4]],"options":{"rows":[{"label":"x"}]}}"#;
        assert!(Spec::read("a", file).unwrap_err().contains("a row is"));
        assert!(Spec::read("Bad Name", "{}").unwrap_err().contains("folder"));
        let file = r#"{"title":"A","icon":[["box",1]]}"#;
        assert!(Spec::read("a", file).unwrap_err().contains("stroke"));
    }

    #[test]
    fn a_row_can_need_others_and_a_pick_name_its_usual_one() {
        let file = r#"{"title":"A","icon":[],"card":true,"options":{"rows":[
            {"pick":"p","of":[["a","A"],["b","B"]],"usual":"b","label":"P"},
            {"toggle":"t","label":"T","when":{"p":["a","b"]}}]}}"#;
        let spec = Spec::read("a", file).unwrap();
        assert!(spec.card && matches!(spec.options[0].kind, Kind::Pick { usual: "b", .. }));
        assert_eq!(spec.options[1].when, [("p", vec!["a".into(), "b".into()])]);
        let wrong = file.replace(r#""usual":"b""#, r#""usual":"c""#);
        assert!(Spec::read("a", &wrong).unwrap_err().contains("usual"));
    }

    #[test]
    fn one_can_join_another() {
        let file = r#"{"title":"A","icon":[],"joins":{"with":"clock","setting":"j","called":"it"},
            "options":{"rows":[{"toggle":"j","label":"J"}]}}"#;
        let joins = Spec::read("a", file).unwrap().joins.unwrap();
        assert_eq!(
            (joins.with, joins.path, joins.called),
            ("clock", "a.j", "it")
        );
        assert!(
            Spec::read("a", r#"{"title":"A","icon":[]}"#)
                .unwrap()
                .joins
                .is_none()
        );
    }

    #[test]
    fn only_a_built_in_one_has_settings_under_another_name_or_is_always_there() {
        let file = r#"{"title":"A","icon":[],"abi":1,"always":true,"keeps":"b","leavesFocus":true,"options":{
            "rows":[{"toggle":"t","label":"T"}],
            "more":{"heading":"More","rows":[{"number":"b.n","usual":2,"min":1,"max":3,"least":0.5,"step":1,"unit":"minutes","label":"N"}]}}}"#;
        let spec = Spec::read("a", file).unwrap();
        assert!(spec.always && spec.leaves_focus && spec.keeps == Some("b"));
        assert_eq!([spec.path("t"), spec.path("b.n")], ["a.t", "b.n"]);
        assert_eq!(
            [spec.options[0].under, spec.options[1].under],
            [None, Some("More")]
        );
        assert!(
            spec.options[1].kind.takes(&0.5.into()) && !spec.options[1].kind.takes(&0.4.into())
        );
        let user = || User {
            file: "a.dll",
            hash: "0",
            state: State::Allowed,
        };
        assert!(
            Spec::read_user("a", file, user())
                .unwrap_err()
                .contains("dot")
        );
        let spec = Spec::read_user("a", &file.replace("b.n", "n"), user()).unwrap();
        assert!(!spec.always && !spec.leaves_focus && spec.keeps.is_none());
    }

    #[test]
    fn a_row_takes_only_its_own_kind() {
        let kind = Kind::Number {
            key: "n",
            usual: 2.0,
            min: 1.0,
            max: 3.0,
            step: 1.0,
            unit: Unit::Count,
            least: 1.0,
            limit: 3.0,
        };
        assert!(kind.takes(&3.into()) && !kind.takes(&4.into()) && !kind.takes(&"2".into()));
        let kind = Kind::Pick {
            key: "p",
            of: &[("a", "A"), ("b", "B")],
            usual: "a",
        };
        assert!(kind.takes(&"b".into()) && !kind.takes(&"c".into()));
    }

    #[test]
    fn a_pick_can_be_on_off_or_something_else() {
        let file = r#"{"title":"A","icon":[],"options":{"rows":[
            {"pick":"p","of":[["auto","Maybe"],[true,"Yes"],[false,"No"]],"usual":false,"label":"P"}]}}"#;
        let kind = &Spec::read("a", file).unwrap().options[0].kind;
        assert_eq!(kind.setting(), Some(("p", false.into())));
        assert!(
            kind.takes(&true.into()) && kind.takes(&"auto".into()) && !kind.takes(&"true".into())
        );
    }

    #[test]
    fn only_a_built_in_one_is_first_or_different_on_each_monitor() {
        let file =
            r#"{"title":"A","icon":[],"abi":1,"first":true,"perMonitor":true,"saysThrough":true}"#;
        let of = |spec: Spec| [spec.first, spec.per_monitor, spec.through];
        assert_eq!(of(Spec::read("a", file).unwrap()), [true; 3]);
        let user = User {
            file: "a.dll",
            hash: "0",
            state: State::Allowed,
        };
        assert_eq!(of(Spec::read_user("a", file, user).unwrap()), [false; 3]);
    }
}
