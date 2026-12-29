//! Tiling: which layout each workspace has, and what to tell GlazeWM so that its windows are in it. GlazeWM only moves a window
//! one step at a time, turns a split or sets a size, so the rest is worked out here on a model of its tree.
//!
//! The layouts, the model and the way from one to the other are neosoft's (MIT, `assets/neosoft-LICENSE.txt`).

pub mod arrange;
pub mod engine;
pub mod layouts;
pub mod map;
pub mod tree;
pub mod workspace;

pub use crate::glaze::Direction as Axis;
use crate::{
    glaze::{Monitor, Workspace},
    settings::{choice, group},
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

choice!(Layout {
    #[default]
    Dwindle,
    Spiral,
    Master,
    Center,
    Columns,
    Rows,
    Grid,
    /// Only splits the window with the focus by its shape.
    Smart,
    /// Leaves the windows alone, only on some workspaces or monitors.
    Off
});
choice!(
    /// Where the master window is. `Auto` is the left, or the top on an upright monitor.
    MasterSide { #[default] Auto, Left, Right, Top, Bottom }
);
choice!(
    /// Where a new window goes: after all the others, after the one with the focus, or before all.
    NewWindows { #[default] Last, Focused, First }
);
group!(Master {
    side: MasterSide = MasterSide::Auto,
    /** In percent. */
    size: f32 = 55.0,
    count: f32 = 1.0
});
group!(Tiling {
    layout: Layout = Layout::Dwindle,
    /// By their names in GlazeWM's settings.
    workspaces: BTreeMap<String, Exception> = BTreeMap::new(),
    /// By their number from the left, or `vertical` and `ultrawide` for all of that shape.
    monitors: BTreeMap<String, Exception> = BTreeMap::new(),
    /// Dwindle and spiral split by the shape of what's left, and not in turns.
    split_by_ratio: bool = true,
    /// Wider than this is split side by side.
    min_aspect_ratio: f32 = 1.4,
    master: Master = Master::default(),
    new_windows: NewWindows = NewWindows::Last,
    /// Puts back windows that were moved or resized by hand.
    force_layout: bool = false,
});

/// What a workspace or monitor has for itself. It goes by the usual settings for the rest.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Exception {
    pub layout: Option<Layout>,
    pub split_by_ratio: Option<bool>,
    pub min_aspect_ratio: Option<f32>,
    pub master: MasterException,
    pub new_windows: Option<NewWindows>,
    pub force_layout: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct MasterException {
    pub side: Option<MasterSide>,
    pub size: Option<f32>,
    pub count: Option<f32>,
}

/// The settings a layout goes by.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub split_by_ratio: bool,
    pub min_ratio: f64,
    pub side: MasterSide,
    /// From 0 to 1.
    pub size: f64,
    pub count: usize,
    pub new_windows: NewWindows,
    pub force: bool,
}

/// What makes a layout look the way it does: two that are equal put the same windows in the same places.
#[derive(Clone, Debug, PartialEq)]
pub struct Key {
    layout: Layout,
    by_ratio: Option<bool>,
    ratio: Option<f64>,
    side: Option<MasterSide>,
    master: Option<(f64, usize)>,
}

impl Layout {
    /// Those there are, without `Off`.
    pub fn real() -> &'static [Self] {
        &Self::ALL[..Self::ALL.len() - 1]
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Dwindle => "Dwindle",
            Self::Spiral => "Spiral",
            Self::Master => "Master stack",
            Self::Center => "Centered master",
            Self::Columns => "Columns",
            Self::Rows => "Rows",
            Self::Grid => "Grid",
            Self::Smart => "Smart split",
            Self::Off => "Off",
        }
    }

    /// Whether it goes by `splitByRatio`, and by the master settings.
    pub fn splits(self) -> bool {
        matches!(self, Self::Dwindle | Self::Spiral)
    }

    pub fn has_master(self) -> bool {
        matches!(self, Self::Master | Self::Center)
    }

    /// Whether it says where windows are, and not only where the next one goes.
    pub fn is_fixed(self) -> bool {
        !matches!(self, Self::Smart | Self::Off)
    }
}

impl Axis {
    pub fn other(self) -> Self {
        match self {
            Self::Horizontal => Self::Vertical,
            Self::Vertical => Self::Horizontal,
        }
    }
}

impl Key {
    pub fn of(layout: Layout, options: &Options) -> Self {
        let ratio = layout == Layout::Smart || (layout.splits() && options.split_by_ratio);
        Self {
            layout,
            by_ratio: layout.splits().then_some(options.split_by_ratio),
            ratio: ratio.then_some(options.min_ratio),
            side: (layout == Layout::Master).then_some(options.side),
            master: layout.has_master().then_some((options.size, options.count)),
        }
    }
}

/// A workspace to pick a layout for, or a monitor, by its name in the settings. Everywhere with neither.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Place {
    #[default]
    Everywhere,
    Monitor(String),
    Workspace {
        name: String,
        on: Spot,
    },
}

/// The monitor something is on.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Spot {
    /// From the left, starting at 1. 0 when it isn't known.
    pub number: usize,
    pub width: f64,
    pub height: f64,
}

impl Spot {
    fn shape(self) -> Option<&'static str> {
        if self.height > self.width {
            Some(VERTICAL)
        } else if self.height > 0.0 && self.width >= self.height * 2.0 {
            Some(ULTRAWIDE)
        } else {
            None
        }
    }
}

pub const VERTICAL: &str = "vertical";
pub const ULTRAWIDE: &str = "ultrawide";

/// Whether monitors can be called that in the settings.
pub fn is_monitor(name: &str) -> bool {
    let number = !name.starts_with('0') && name.bytes().all(|byte| byte.is_ascii_digit());
    [VERTICAL, ULTRAWIDE].contains(&name) || (!name.is_empty() && number)
}

/// Where the workspace with this id is, and which one it is.
pub fn find<'a>(monitors: &'a [Monitor], id: &str) -> Option<(Spot, &'a Workspace)> {
    each(monitors).find(|(_, workspace)| workspace.id == id)
}

/// Every workspace with the monitor it's on.
pub fn each(monitors: &[Monitor]) -> impl Iterator<Item = (Spot, &Workspace)> {
    monitors.iter().enumerate().flat_map(|(index, monitor)| {
        let spot = Spot {
            number: index + 1,
            width: monitor.width,
            height: monitor.height,
        };
        monitor.workspaces.iter().map(move |one| (spot, one))
    })
}

/// A place to pick in the settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Named {
    pub id: String,
    pub name: String,
    pub place: Place,
    /// Of the monitor it's on, or one like it.
    pub width: f64,
    pub height: f64,
}

/// The workspace the keyboard is on.
pub fn current(monitors: &[Monitor]) -> Option<(Spot, &Workspace)> {
    each(monitors).find(|(_, workspace)| workspace.has_focus)
}

impl Exception {
    /// With only the setting that's at this path in `Tiling`.
    pub fn only(path: &str, value: Value) -> Option<Self> {
        let mut parts = path.rsplit('.');
        let last = json!({ parts.next()?: value });
        let all = parts.fold(last, |inside, part| json!({ part: inside }));
        serde_json::from_value(all).ok()
    }

    /// With what's set in `other` instead.
    fn with(&self, other: &Self) -> Self {
        let master = MasterException {
            side: other.master.side.or(self.master.side),
            size: other.master.size.or(self.master.size),
            count: other.master.count.or(self.master.count),
        };
        Self {
            layout: other.layout.or(self.layout),
            split_by_ratio: other.split_by_ratio.or(self.split_by_ratio),
            min_aspect_ratio: other.min_aspect_ratio.or(self.min_aspect_ratio),
            master,
            new_windows: other.new_windows.or(self.new_windows),
            force_layout: other.force_layout.or(self.force_layout),
        }
    }

    /// As it's in the file: only what's set, and the name alone for nothing but a layout.
    fn written(&self) -> Value {
        fn set(value: Value) -> Option<Value> {
            match value {
                Value::Null => None,
                Value::Object(map) => {
                    let map: Map<_, _> = map
                        .into_iter()
                        .filter_map(|(key, value)| Some((key, set(value)?)))
                        .collect();
                    (!map.is_empty()).then_some(Value::Object(map))
                }
                value => Some(value),
            }
        }
        match set(json!(self)) {
            Some(Value::Object(map)) if map.len() == 1 && map.contains_key("layout") => {
                map["layout"].clone()
            }
            value => value.unwrap_or_else(|| json!({})),
        }
    }

    pub fn problem(&self) -> Option<&'static str> {
        let within = |value: Option<f32>, low, high| value.is_none_or(|v| v >= low && v <= high);
        let whole = self.master.count.is_none_or(|count| count.fract() == 0.0);
        let fits = within(self.min_aspect_ratio, 0.1, 10.0)
            && within(self.master.size, 10.0, 90.0)
            && within(self.master.count, 1.0, 5.0);
        (!(fits && whole)).then_some("it's out of range")
    }
}

impl Tiling {
    /// Everything that can have settings of its own: what's there now, and what the settings name besides.
    pub fn places(&self, monitors: &[Monitor]) -> Vec<Named> {
        const USUAL: Spot = Spot {
            number: 0,
            width: 1920.0,
            height: 1080.0,
        };
        let named = |id: String, name: &str, place, on: Spot| {
            let on = if on.width > 0.0 && on.height > 0.0 {
                on
            } else {
                USUAL
            };
            Named {
                id,
                name: name.into(),
                place,
                width: on.width,
                height: on.height,
            }
        };
        let spots: Vec<_> = monitors
            .iter()
            .enumerate()
            .map(|(index, monitor)| Spot {
                number: index + 1,
                width: monitor.width,
                height: monitor.height,
            })
            .collect();
        let first = spots.first().copied().unwrap_or(USUAL);
        let mut all = vec![named(
            "everywhere".into(),
            "Everywhere",
            Place::Everywhere,
            first,
        )];

        let mut numbers: Vec<_> = spots.iter().map(|spot| spot.number).collect();
        numbers.extend(
            self.monitors
                .keys()
                .filter_map(|name| name.parse::<usize>().ok()),
        );
        numbers.sort();
        numbers.dedup();
        for number in numbers {
            let on = spots.iter().find(|spot| spot.number == number);
            all.push(named(
                format!("monitor {number}"),
                &format!("Monitor {number}"),
                Place::Monitor(number.to_string()),
                on.copied().unwrap_or(USUAL),
            ));
        }
        for (shape, name, width, height) in [
            (VERTICAL, "Upright", 1080.0, 1920.0),
            (ULTRAWIDE, "Ultrawide", 3440.0, 1440.0),
        ] {
            let there = spots.iter().find(|spot| spot.shape() == Some(shape));
            if there.is_some() || self.monitors.contains_key(shape) {
                let like = Spot {
                    number: 0,
                    width,
                    height,
                };
                let on = there.copied().unwrap_or(like);
                all.push(named(
                    format!("monitor {shape}"),
                    name,
                    Place::Monitor(shape.into()),
                    on,
                ));
            }
        }

        // A number alone could be a monitor's.
        let called = |label: &str| match label.chars().count() {
            ..=2 => format!("Workspace {label}"),
            _ => label.to_owned(),
        };
        let mut workspace = |name: &str, label: &str, on| {
            let id = format!("workspace {name}");
            if !all.iter().any(|one| one.id == id) {
                let name = name.to_owned();
                all.push(named(id, label, Place::Workspace { name, on }, on));
            }
        };
        for (on, there) in each(monitors) {
            workspace(&there.name, &called(there.label()), on);
        }
        for name in self.workspaces.keys() {
            workspace(name, &called(name), Spot::default());
        }
        all
    }

    pub fn problem(&self) -> Option<&'static str> {
        if self.layout == Layout::Off {
            return Some("only a workspace or a monitor can be off. `autoTiling` is for all");
        }
        if !self.monitors.keys().all(|name| is_monitor(name)) {
            return Some("monitors are called `vertical`, `ultrawide` or by their number");
        }
        let usual = Exception {
            min_aspect_ratio: Some(self.min_aspect_ratio),
            master: MasterException {
                side: None,
                size: Some(self.master.size),
                count: Some(self.master.count),
            },
            ..Exception::default()
        };
        let own = self.workspaces.values().chain(self.monitors.values());
        std::iter::once(&usual)
            .chain(own)
            .find_map(Exception::problem)
    }

    /// What a place has for itself, or its monitor has: a workspace's own first, then that of its monitor's number, then
    /// that of its shape.
    pub fn exception(&self, place: &Place) -> Option<&Exception> {
        match place {
            Place::Everywhere => None,
            Place::Monitor(name) => self.monitors.get(name),
            Place::Workspace { name, on } => {
                self.workspaces.get(name).or_else(|| self.inherited(*on))
            }
        }
    }

    fn inherited(&self, on: Spot) -> Option<&Exception> {
        let number = self.monitors.get(&on.number.to_string());
        number.or_else(|| self.monitors.get(on.shape()?))
    }

    /// Whether a place has settings of its own.
    pub fn is_own(&self, place: &Place) -> bool {
        match place {
            Place::Everywhere => false,
            Place::Monitor(name) => self.monitors.contains_key(name),
            Place::Workspace { name, .. } => self.workspaces.contains_key(name),
        }
    }

    /// The settings as they are in a place, with those of its own in place of the usual ones.
    pub fn at(&self, place: &Place) -> Self {
        self.with(self.exception(place))
    }

    fn with(&self, exception: Option<&Exception>) -> Self {
        let none = Exception::default();
        let own = exception.unwrap_or(&none);
        Self {
            layout: own.layout.unwrap_or(self.layout),
            split_by_ratio: own.split_by_ratio.unwrap_or(self.split_by_ratio),
            min_aspect_ratio: own.min_aspect_ratio.unwrap_or(self.min_aspect_ratio),
            master: Master {
                side: own.master.side.unwrap_or(self.master.side),
                size: own.master.size.unwrap_or(self.master.size),
                count: own.master.count.unwrap_or(self.master.count),
            },
            new_windows: own.new_windows.unwrap_or(self.new_windows),
            force_layout: own.force_layout.unwrap_or(self.force_layout),
            ..self.clone()
        }
    }

    pub fn options(&self) -> Options {
        // Without the noise of a short fraction in a long one.
        let clean = |value: f32| (f64::from(value) * 1e4).round() / 1e4;
        Options {
            split_by_ratio: self.split_by_ratio,
            min_ratio: clean(self.min_aspect_ratio),
            side: self.master.side,
            size: clean(self.master.size) / 100.0,
            count: self.master.count as usize,
            new_windows: self.new_windows,
            force: self.force_layout,
        }
    }

    /// The setting to change, and what to, so that a place has these settings for itself. What it had stays, or what it had
    /// from its monitor, as it would lose that otherwise.
    pub fn changed(&self, place: &Place, change: &Exception) -> Option<(&'static str, Value)> {
        let own = self.exception(place).cloned().unwrap_or_default();
        self.kept(place, Some(own.with(change)))
    }

    /// The same for a place that goes back to the usual settings.
    pub fn forgotten(&self, place: &Place) -> Option<(&'static str, Value)> {
        self.kept(place, None)
    }

    fn kept(&self, place: &Place, own: Option<Exception>) -> Option<(&'static str, Value)> {
        let (path, all, name) = match place {
            Place::Everywhere => return None,
            Place::Monitor(name) => ("tiling.monitors", &self.monitors, name),
            Place::Workspace { name, .. } => ("tiling.workspaces", &self.workspaces, name),
        };
        let mut all: Map<String, Value> = all
            .iter()
            .map(|(name, own)| (name.clone(), own.written()))
            .collect();
        match own {
            Some(own) => _ = all.insert(name.clone(), own.written()),
            None => _ = all.remove(name),
        }
        Some((path, Value::Object(all)))
    }

    /// The same for another layout. A workspace has nothing of its own any more once that makes no difference.
    pub fn picked(&self, place: &Place, layout: Layout) -> Option<(&'static str, Value)> {
        let change = Exception {
            layout: Some(layout),
            ..Exception::default()
        };
        if let Place::Workspace { on, .. } = place {
            let own = self.exception(place).cloned().unwrap_or_default();
            let usual = self.with(self.inherited(*on));
            let effect = |tiling: &Self| {
                let options = tiling.options();
                let fixed = tiling.layout.is_fixed();
                let rest = fixed.then_some((options.new_windows, options.force));
                (Key::of(tiling.layout, &options), rest)
            };
            if effect(&self.with(Some(&own.with(&change)))) == effect(&usual) {
                return self.forgotten(place);
            }
        }
        self.changed(place, &change)
    }

    /// The layout so many further on in a place, around and around. None where tiling is off.
    pub fn next(&self, place: &Place, by: isize) -> Option<Layout> {
        let all = Layout::real();
        let now = all.iter().position(|one| *one == self.at(place).layout)?;
        let next = (now as isize + by).rem_euclid(all.len() as isize);
        Some(all[next as usize])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    fn read(tiling: Value) -> (Tiling, Vec<String>) {
        let (settings, ignored) = Settings::read(&json!({ "tiling": tiling }).to_string());
        (settings.tiling, ignored)
    }

    fn workspace(name: &str, number: usize, width: f64, height: f64) -> Place {
        let on = Spot {
            number,
            width,
            height,
        };
        Place::Workspace {
            name: name.into(),
            on,
        }
    }

    #[test]
    fn a_workspace_comes_before_its_monitor_and_a_number_before_a_shape() {
        let (tiling, ignored) = read(json!({
            "layout": "grid",
            "workspaces": {"4": {"layout": "master", "master": {"size": 70, "side": "right"}}, "a.b/c": "off"},
            "monitors": {"vertical": "rows", "2": {"layout": "columns", "forceLayout": true}, "ultrawide": "center"},
        }));
        assert!(ignored.is_empty(), "{ignored:?}");
        let at = |name, number, width, height| tiling.at(&workspace(name, number, width, height));
        assert_eq!(at("1", 1, 1920.0, 1080.0).layout, Layout::Grid);
        assert_eq!(at("1", 1, 1080.0, 1920.0).layout, Layout::Rows);
        assert_eq!(at("1", 1, 5120.0, 1440.0).layout, Layout::Center);
        let second = at("1", 2, 1080.0, 1920.0);
        assert_eq!(
            (second.layout, second.force_layout),
            (Layout::Columns, true)
        );
        let own = at("4", 2, 1080.0, 1920.0);
        assert_eq!((own.layout, own.force_layout), (Layout::Master, false));
        assert_eq!(
            (own.master.side, own.master.size),
            (MasterSide::Right, 70.0)
        );
        assert_eq!(own.master.count, 1.0);
        assert_eq!(at("a.b/c", 1, 100.0, 100.0).layout, Layout::Off);
    }

    #[test]
    fn a_mistake_in_one_place_leaves_the_rest() {
        let (tiling, ignored) = read(json!({
            "layout": "off", "minAspectRatio": 11, "master": {"size": 5, "count": 2},
            "workspaces": {"1": "nope", "2": {"layout": "rows", "master": {"size": 95, "count": 3}, "x": 1}, "3": 7},
            "monitors": {"0": "rows", "left": "rows", "12": "rows"},
        }));
        assert_eq!(ignored.len(), 9, "{ignored:#?}");
        assert_eq!((tiling.layout, tiling.master.count), (Layout::Dwindle, 2.0));
        let two = &tiling.workspaces["2"];
        assert_eq!((two.layout, two.master.size), (Some(Layout::Rows), None));
        assert_eq!(two.master.count, Some(3.0));
        assert_eq!(tiling.monitors.keys().collect::<Vec<_>>(), ["12"]);
        assert_eq!(tiling.workspaces.len(), 1);
    }

    #[test]
    fn picking_a_layout_keeps_what_else_is_set_and_the_file_short() {
        let change = |tiling: &Tiling, (path, value): (&'static str, Value)| {
            let text = json!({ "tiling": {
                "layout": tiling.layout,
                "monitors": tiling.kept(&Place::Monitor("0".into()), None).unwrap().1,
                "workspaces": tiling.kept(&workspace("", 0, 0.0, 0.0), None).unwrap().1,
            }});
            let text = Settings::edit(&text.to_string(), path, value).unwrap();
            let (settings, ignored) = Settings::read(&text);
            assert!(ignored.is_empty(), "{ignored:?}");
            settings.tiling
        };
        let (start, _) =
            read(json!({"monitors": {"2": {"layout": "master", "master": {"size": 70}}}}));
        let one = workspace("1", 2, 1920.0, 1080.0);
        assert_eq!(start.next(&one, 1), Some(Layout::Center));
        let edit = start.picked(&one, Layout::Center).unwrap();
        assert_eq!(
            edit.1,
            json!({"1": {"layout": "center", "master": {"size": 70.0}}})
        );
        let then = change(&start, edit);
        assert_eq!(
            (then.at(&one).layout, then.at(&one).master.size),
            (Layout::Center, 70.0)
        );
        // Back to what the monitor has anyway, it's not its own any more.
        let back = change(&then, then.picked(&one, Layout::Master).unwrap());
        assert_eq!(back, start);
        // The side makes a difference with a layout that has one only.
        let elsewhere = workspace("2", 1, 1920.0, 1080.0);
        let edit = start.picked(&elsewhere, Layout::Grid).unwrap();
        assert_eq!(edit, ("tiling.workspaces", json!({"2": "grid"})));
        let monitor = Place::Monitor("vertical".into());
        let edit = start.picked(&monitor, Layout::Dwindle).unwrap();
        assert_eq!(change(&start, edit).monitors.len(), 2);
        assert_eq!(
            start.forgotten(&Place::Monitor("2".into())).unwrap().1,
            json!({})
        );
    }

    #[test]
    fn layouts_go_around() {
        let (tiling, _) = read(json!({"layout": "smart", "workspaces": {"1": "off"}}));
        let place = workspace("2", 1, 1.0, 1.0);
        assert_eq!(tiling.next(&place, 1), Some(Layout::Dwindle));
        assert_eq!(tiling.next(&place, -1), Some(Layout::Grid));
        assert_eq!(tiling.next(&workspace("1", 1, 1.0, 1.0), 1), None);
    }

    #[test]
    fn only_what_a_layout_goes_by_counts() {
        let key = |layout, value| Key::of(layout, &read(value).0.options());
        let (plain, side) = (json!({}), json!({"master": {"side": "right"}}));
        assert_eq!(
            key(Layout::Center, plain.clone()),
            key(Layout::Center, side.clone())
        );
        assert_ne!(
            key(Layout::Master, plain.clone()),
            key(Layout::Master, side)
        );
        let ratio = json!({"minAspectRatio": 2, "splitByRatio": false});
        assert_eq!(
            key(Layout::Rows, plain.clone()),
            key(Layout::Rows, ratio.clone())
        );
        assert_ne!(key(Layout::Smart, plain), key(Layout::Smart, ratio));
    }

    #[test]
    fn places_are_those_there_and_those_in_the_file() {
        let text = r#"{"tiling":{"workspaces":{"9":"rows","1":"grid"},"monitors":{"4":"rows","ultrawide":"center"}}}"#;
        let tiling = Settings::read(text).0.tiling;
        let workspace = |name: &str| Workspace {
            id: format!("id-{name}"),
            name: name.into(),
            ..Workspace::default()
        };
        let monitor = |width, height, names: &[&str]| Monitor {
            device_name: String::new(),
            width,
            height,
            workspaces: names.iter().map(|name| workspace(name)).collect(),
        };
        let monitors = [
            monitor(2560.0, 1440.0, &["1", "2"]),
            monitor(1080.0, 1920.0, &["3"]),
        ];
        let places = tiling.places(&monitors);
        let ids: Vec<_> = places.iter().map(|place| &*place.id).collect();
        assert_eq!(
            ids,
            [
                "everywhere",
                "monitor 1",
                "monitor 2",
                "monitor 4",
                "monitor vertical",
                "monitor ultrawide",
                "workspace 1",
                "workspace 2",
                "workspace 3",
                "workspace 9"
            ]
        );
        assert_eq!(
            places
                .iter()
                .filter(|place| place.width < place.height)
                .count(),
            3
        );
        assert_eq!(Tiling::default().places(&[]).len(), 1);
        // A change in one of them is only for that one.
        let change = Exception::only("master.size", json!(60)).unwrap();
        let (path, value) = tiling.changed(&places[6].place, &change).unwrap();
        assert_eq!(path, "tiling.workspaces");
        assert_eq!(
            value,
            json!({"9": "rows", "1": {"layout": "grid", "master": {"size": 60.0}}})
        );
        assert!(Exception::only("layout", json!("nope")).is_none());
    }
}
