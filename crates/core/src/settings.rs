//! The settings, in one JSON file. Names follow neosoft's where it has the same setting, so that its exports can be
//! imported later. A value that isn't valid is ignored, and everything else still applies.

pub use crate::arrangement::Arrangement;
use crate::arrangement::{Side, from_before, without_gone, written};
use crate::hidden::seen_sides;
use crate::{
    color::{Rgb, theme},
    colors::{self, Colors},
    keys::Bound,
    presets::{Palette, Picked, Theme},
    registry,
    tiling::{Exception, Tiling, is_monitor},
    widget,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    borrow::Cow,
    collections::BTreeMap,
    sync::{Mutex, PoisonError},
};

macro_rules! choice {
    ($(#[$meta:meta])* $name:ident { $($(#[$inner:meta])* $variant:ident),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
        #[serde(rename_all = "kebab-case")]
        pub enum $name { $($(#[$inner])* $variant),+ }
        impl $name { pub const ALL: &'static [$name] = &[$($name::$variant),+]; }
    };
}

pub(crate) use choice;

choice!(Skin {
    /// As neosoft looks, which it was named after once.
    #[default]
    #[serde(alias = "neosoft")]
    Solid,
    Glass
});
choice!(
    /// What glass is made of.
    Backdrop {
        /// The windows behind, blurred by the compositor.
        #[default] Live,
        /// The wallpaper, blurred once.
        Wallpaper,
    }
);
choice!(
    /// What the adaptive theme goes by: what's behind each group, or behind all of a bar's together.
    AdaptiveBy { #[default] Group, Bar }
);
choice!(Edge {
    Top,
    #[default]
    Bottom
});
choice!(
    /// The background behind the islands, and where it's the strongest.
    Gradient {
        /// There used to be an even one too.
        #[serde(alias = "solid")]
        Top,
        Bottom,
        #[default] Disabled
    }
);
choice!(
    /// When an island fades under the pointer, to see what's behind it.
    HoverFade { Off, #[default] Clickthrough, Always }
);
/// What can be arranged on the bar: one of Quartz's own sections, or a widget, by a number that stands for its name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Item(u16);

macro_rules! own {
    ($($number:literal $name:ident $text:literal),+) => {
        /// Quartz's own, to `use` by their names alone.
        #[allow(non_upper_case_globals)]
        pub mod items {
            $(pub const $name: super::Item = super::Item($number);)+
        }
        #[allow(non_upper_case_globals)]
        impl Item {
            $(pub const $name: Item = items::$name;)+
        }
        const OWN: &[&str] = &[$($text),+];
    };
}

own!(0 Gear "gear");

/// All of them that are there, in the order they're in at first: those that are first, and each other widget after the one it names, or before the
/// settings button, and those that stay last right before that. Built anew only when other widgets come or go.
fn all_now() -> &'static [Item] {
    static ALL: Mutex<Option<(u32, &[Item])>> = Mutex::new(None);
    let mut all = ALL.lock().unwrap_or_else(PoisonError::into_inner);
    let changes = registry::changes();
    if let Some((of, items)) = *all
        && of == changes
    {
        return items;
    }
    let mut items: Vec<Item> = (0..OWN.len() as u16).map(Item).collect();
    let mut waiting: Vec<_> = (0..registry::len())
        .filter_map(|at| Some((Item((OWN.len() + at) as u16), registry::spec(at)?)))
        .collect();
    let first: Vec<_> = waiting.extract_if(.., |(_, spec)| spec.first).collect();
    items.splice(0..0, first.into_iter().map(|one| one.0));
    let last: Vec<_> = waiting.extract_if(.., |(_, spec)| spec.last).collect();
    // One may stand after another, which goes in first.
    loop {
        let before = waiting.len();
        waiting.retain(|(item, spec)| {
            let after = items.iter().position(|other| other.name() == spec.after);
            after.inspect(|at| items.insert(at + 1, *item)).is_none()
        });
        if waiting.len() == before {
            break;
        }
    }
    for (item, _) in waiting.into_iter().chain(last) {
        let gear = items.iter().position(|other| *other == Item::Gear);
        items.insert(gear.unwrap_or(items.len()), item);
    }
    let items = items.leak();
    *all = Some((changes, items));
    items
}

impl Item {
    pub fn all() -> &'static [Item] {
        all_now()
    }

    /// As it's in the file.
    pub fn name(self) -> &'static str {
        match OWN.get(usize::from(self.0)) {
            Some(name) => name,
            None => registry::name(usize::from(self.0) - OWN.len()),
        }
    }

    /// What it says of itself, if it's a widget that's there.
    pub fn widget(self) -> Option<&'static widget::Spec> {
        registry::spec(usize::from(self.0).checked_sub(OWN.len())?)
    }

    /// Whether it stays at the end of the bar.
    pub fn stays_last(self) -> bool {
        self.widget().is_some_and(|spec| spec.last)
    }

    /// Whether it's of a widget that isn't there any more, or not yet. It keeps its place, and shows nowhere.
    pub fn is_gone(self) -> bool {
        usize::from(self.0) >= OWN.len() && self.widget().is_none()
    }

    /// One of those there are.
    pub fn named(name: &str) -> Option<Item> {
        Item::all().iter().copied().find(|item| item.name() == name)
    }

    /// The same, or else one that's gone: a name in the file that could be a widget's.
    pub fn remembered(name: &str) -> Option<Item> {
        match OWN.iter().position(|own| *own == name) {
            Some(at) => Some(Item(at as u16)),
            None => Some(Item((OWN.len() + registry::remember(name)?) as u16)),
        }
    }
}

impl std::fmt::Debug for Item {
    fn fmt(&self, to: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        to.write_str(self.name())
    }
}

impl Serialize for Item {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(self.name())
    }
}

impl<'de> Deserialize<'de> for Item {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let name = String::deserialize(from)?;
        let wrong = || serde::de::Error::custom(format!("unknown variant `{name}`"));
        Item::remembered(&name).ok_or_else(wrong)
    }
}
choice!(NetworkUnits {
    #[default]
    Bytes,
    Bits
});
choice!(Animations {
    All,
    #[default]
    Interactive,
    None
});

/// `true`, `false`, or `"auto"` for whatever fits best.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Show {
    #[default]
    Auto,
    Always,
    Never,
}

impl Serialize for Show {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        match self {
            Show::Auto => to.serialize_str("auto"),
            show => to.serialize_bool(*show == Show::Always),
        }
    }
}

impl<'de> Deserialize<'de> for Show {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        match Value::deserialize(from)? {
            Value::Bool(true) => Ok(Show::Always),
            Value::Bool(false) => Ok(Show::Never),
            Value::String(text) if text == "auto" => Ok(Show::Auto),
            _ => Err(serde::de::Error::custom(
                "it has to be true, false or \"auto\"",
            )),
        }
    }
}

macro_rules! group {
    ($(#[$meta:meta])* $name:ident { $($(#[$inner:meta])* $field:ident: $kind:ty = $default:expr),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase", default)]
        pub struct $name { $($(#[$inner])* pub $field: $kind),+ }
        impl Default for $name { fn default() -> Self { Self { $($field: $default),+ } } }
    };
}

pub(crate) use group;

group!(Glass {
    backdrop: Backdrop = Backdrop::Live,
    /** How opaque the tint over the backdrop is: what's behind shows through for all the rest. */
    tint: f32 = 0.7,
    /// Text on the glass turns light or dark by what's behind it, and isn't only in the theme's colour.
    adaptive_text: bool = true
});
group!(Bar {
    direction: Edge = Edge::Bottom,
    /// From the edge of the screen, in pixels at 100% scaling, like every length here.
    margin: f32 = 8.0,
    /// Hangs from the edge of the screen instead, and curves out into it.
    attached: bool = false,
    height: f32 = 40.0,
    /// Between the islands, without the curves of attached ones.
    group_gap: f32 = 9.0,
    /// Ends straight where an island is at the side of the bar.
    attach_sides: bool = true,
    outer_margin_left: f32 = 0.0,
    outer_margin_right: f32 = 0.0,
    /// The middle of the screen, and not of what's left between the margins.
    keep_middle_centered: bool = true,
    /// What of the islands in the center is in the exact center, with the rest around it.
    pin_to_center: Option<Item> = None,
    gradient: Gradient = Gradient::Disabled,
    /// `all`, `primary`, or a name like `\\.\DISPLAY2`.
    monitor: String = "all".into(),
    /// What only the main monitor's bar has, when there's more than one bar.
    primary_monitor_only: Vec<Item> = vec![Item::remembered("network").expect("a name"), Item::remembered("media").expect("a name"), Item::remembered("volume").expect("a name")],
    /// Keeps other windows off the space of the bar, which changes the screen for every program.
    reserve_space: bool = false,
    /// Lets every click through to what's behind.
    click_through: bool = false,
    hover_fade: HoverFade = HoverFade::Clickthrough,
    /** How opaque an island is while it's faded, in percent. */
    hover_opacity: f32 = 25.0,
    /// A sign while the settings file has mistakes.
    warnings: bool = true,
    /// Takes the focus from a borderless game while the pointer is on the bar, as a game that has it sees every click.
    hold_focus: bool = false,
});
group!(
    /// What each key does. All of them are empty until someone sets one.
    Keys {
        click_through: Bound = Bound(None),
        toggle_bar: Bound = Bound(None),
        move_bar: Bound = Bound(None),
        open_settings: Bound = Bound(None),
        mute: Bound = Bound(None),
        volume_up: Bound = Bound(None),
        volume_down: Bound = Bound(None),
        play_pause: Bound = Bound(None),
        next: Bound = Bound(None),
        previous: Bound = Bound(None),
        open_volume: Bound = Bound(None),
        open_player: Bound = Bound(None),
        open_calendar: Bound = Bound(None),
        open_network: Bound = Bound(None),
        open_system: Bound = Bound(None),
        open_power: Bound = Bound(None),
        open_limits: Bound = Bound(None),
        open_tray: Bound = Bound(None),
        open_tiling: Bound = Bound(None),
        auto_tiling: Bound = Bound(None),
        next_layout: Bound = Bound(None),
        previous_layout: Bound = Bound(None),
        reset_layout: Bound = Bound(None),
        toggle_timer: Bound = Bound(None),
        toggle_focus: Bound = Bound(None),
    }
);
group!(ThemeSettings {
    preset: String = "tau".into(),
    /// Each island takes the dark or the light one of the palette by how light it is behind it.
    adaptive: bool = false,
    adaptive_by: AdaptiveBy = AdaptiveBy::Group,
    /// What was last picked of the palette for each side. Empty is its first.
    light_backdrop_preset: String = String::new(),
    dark_backdrop_preset: String = String::new(),
    /** From how light on it counts as light, in percent. */
    adaptive_threshold: f32 = 50.0,
    /// Dark when it's light behind, and light when it's dark.
    adaptive_invert: bool = false,
    /// Colours on top of the preset, by neosoft's names.
    /** One's own colours, by the theme they were made on. */
    colors: BTreeMap<String, Colors> = BTreeMap::new(),
    /// An installed font, or empty for Figtree.
    font_family: String = String::new(),
    font_size: f32 = 14.0,
    radius: f32 = 20.0
});
group!(
    /// Whether each is on the bar, where it gives way when there's no room. A file from before can say `"auto"`, which is on.
    Sections {
    /// Whether each widget shows, by its name, but for those that always do.
    #[serde(flatten)]
    widgets: BTreeMap<String, bool> = switches(),
    /// The button that opens the settings. Right-clicking the bar does that too.
    gear: bool = true,
}
);
group!(Updates {
    /// Asks GitHub once a day whether there's a newer version, and says so.
    check: bool = true
});
group!(Performance {
    animations: Animations = Animations::Interactive
});
group!(Settings {
    skin: Skin = Skin::Solid,
    glass: Glass = Glass::default(),
    bar: Bar = Bar::default(),
    theme: ThemeSettings = ThemeSettings::default(),
    sections: Sections = Sections::default(),
    arrangement: Arrangement = Arrangement::default(),
    /// The settings of each widget that has any, under its name.
    #[serde(flatten)]
    widgets: BTreeMap<String, Value> = widget_defaults(),
    /// Has GlazeWM keep the windows of each workspace in a layout.
    auto_tiling: bool = false,
    tiling: Tiling = Tiling::default(),
    /// Hears of windows that are resized, which only newer versions of GlazeWM say.
    live_window_sizes: bool = false,
    updates: Updates = Updates::default(),
    performance: Performance = Performance::default(),
    keys: Keys = Keys::default(),
});

fn switches() -> BTreeMap<String, bool> {
    let all = registry::specs().into_iter().filter(|spec| !spec.always);
    all.map(|spec| (spec.name.into(), spec.on_at_first))
        .collect()
}

impl Sections {
    /// Whether this widget shows.
    pub fn of_widget(&self, name: &str) -> bool {
        self.widgets.get(name).copied().unwrap_or(false)
    }

    /// The same, but for one that always shows and so has no switch.
    pub fn on(&self, spec: &crate::widget::Spec) -> bool {
        spec.always || self.of_widget(spec.name)
    }
}

fn widget_defaults() -> BTreeMap<String, Value> {
    let mut all = BTreeMap::new();
    let mut theirs = Map::new();
    for spec in registry::specs() {
        let mut settings = Map::new();
        for (key, value) in spec.options.iter().filter_map(|row| row.kind.setting()) {
            match key.split_once('.') {
                Some((group, key)) => {
                    let group = all
                        .entry(group.to_owned())
                        .or_insert_with(|| Value::Object(Map::new()));
                    group[key] = value;
                }
                None => _ = settings.insert(key.into(), value),
            }
        }
        if settings.is_empty() {
            continue;
        }
        if spec.user.is_some() {
            theirs.insert(spec.name.into(), settings.into());
        } else {
            all.insert(spec.name.to_owned(), settings.into());
        }
    }
    if !theirs.is_empty() {
        all.insert(THEIRS.to_owned(), theirs.into());
    }
    all
}

/// Where the settings of widgets the owner has dropped in are, each under its name.
pub const THEIRS: &str = "widgets";

impl Settings {
    /// The settings of a widget by their keys, if it has any.
    pub fn options_of(&self, spec: &widget::Spec) -> Option<Cow<'_, Value>> {
        let own = self.group_of(spec);
        let keys = spec
            .options
            .iter()
            .filter_map(|row| Some(row.kind.setting()?.0));
        let mut others = keys.filter(|key| key.contains('.')).peekable();
        if others.peek().is_none() {
            return own.map(Cow::Borrowed);
        }
        let mut all = own.cloned().unwrap_or_else(|| Value::Object(Map::new()));
        for key in others {
            all[key] = self.option_of(spec, key).cloned().unwrap_or_default();
        }
        Some(Cow::Owned(all))
    }

    /// One of them.
    pub fn option_of(&self, spec: &widget::Spec, key: &str) -> Option<&Value> {
        match key.split_once('.') {
            Some((group, key)) => self.widgets.get(group)?.get(key),
            None => self.group_of(spec)?.get(key),
        }
    }

    fn group_of(&self, spec: &widget::Spec) -> Option<&Value> {
        if spec.user.is_some() {
            self.widgets.get(THEIRS)?.get(spec.name)
        } else {
            self.widgets.get(spec.name)
        }
    }
}

/// Whether a setting that nothing has is of a widget that may be gone, so that there's nothing wrong with it.
fn of_gone(path: &[String], value: &Value, given: &Map<String, Value>) -> bool {
    let gone = |name: &String| registry::plain(name) && Item::named(name).is_none();
    match path {
        [first, ..] if first == THEIRS => true,
        [first, name] if first == "sections" => {
            gone(name) && serde_json::from_value::<Show>(value.clone()).is_ok()
        }
        // Those of a built-in one that was taken out: only if the file shows that there was one of that name.
        [name] => {
            let shown = given
                .get("sections")
                .is_some_and(|all| all.get(name).is_some());
            let placed = given
                .get("arrangement")
                .is_some_and(|all| all.to_string().contains(&format!("\"{name}\"")));
            value.is_object() && gone(name) && (shown || placed)
        }
        _ => false,
    }
}

/// Settings there used to be. A file from before can still have them, and nothing is wrong with it then.
const GONE: [&str; 6] = [
    "bar.tips",
    "bar.backgroundSpan",
    "workspaces.showDirection",
    "sections.tiling",
    "sections.home",
    "keys.openHome",
];

/// Whether a change of this goes with others: they say together which themes show.
fn virtually_theme(path: &str) -> bool {
    path.starts_with("palette.") || ["theme.preset", "theme.adaptive"].contains(&path)
}

impl ThemeSettings {
    /// The colours that were changed on the theme that's picked.
    pub fn own(&self) -> &Colors {
        static NONE: Colors = Colors::new();
        self.colors.get(&self.preset).unwrap_or(&NONE)
    }

    pub fn picked(&self) -> Picked {
        Picked {
            preset: self.preset.clone(),
            last: [
                self.dark_backdrop_preset.clone(),
                self.light_backdrop_preset.clone(),
            ],
        }
    }

    /// There used to be any two themes for the dark and the light, and `preset` did nothing then. They're of one palette now.
    fn repair(&mut self) {
        let of = |name: &str| Palette::of(name).map(|palette| palette.id);
        let sides = [&self.dark_backdrop_preset, &self.light_backdrop_preset];
        let given = sides.into_iter().find(|name| !name.is_empty());
        if self.adaptive
            && let Some(given) = given
            && sides.iter().all(|name| of(name) != of(&self.preset))
        {
            self.preset = given.clone();
        }
    }
}

impl Settings {
    /// Settings from a file's text, with what was ignored and why.
    pub fn read(text: &str) -> (Self, Vec<String>) {
        let given = match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
            Ok(Value::Object(given)) => given,
            Ok(_) => {
                return (
                    Self::default(),
                    vec!["the file has to hold an object".into()],
                );
            }
            Err(error) => {
                return (
                    Self::default(),
                    vec![format!("the file isn't JSON: {error}")],
                );
            }
        };
        let mut all = serde_json::to_value(Self::default()).expect("the defaults are plain data");
        let given = without_gone(given);
        let (mut given, mut ignored) = from_before(&given).unwrap_or((given, Vec::new()));
        by_theme(&mut given);
        by_progress(&mut given);
        by_show(&mut given);
        apply(&mut all, &given, &given, &mut Vec::new(), &mut ignored);
        let mut settings: Self = serde_json::from_value(all).expect("each value was tried");
        // Only all parts together say how many groups there are.
        let problem = settings.arrangement.repair();
        ignored.extend(problem.map(|problem| format!("arrangement: {problem}")));
        // A widget that's gone still has its place. A name that's nowhere else is a slip.
        if let Some(pinned) = settings.bar.pin_to_center.filter(|item| item.is_gone()) {
            let name = pinned.name();
            let at = |key: &str| given.get(key).map(Value::to_string).unwrap_or_default();
            if ![at("arrangement"), at("sections")]
                .iter()
                .any(|all| all.contains(&format!("\"{name}\"")))
            {
                ignored.push(format!(
                    "bar.pinToCenter: there's no section called `{name}`"
                ));
            }
        }
        settings.theme.repair();
        // Nor whether colours point back at each other.
        for own in settings.theme.colors.values_mut() {
            ignored.extend(colors::repair(own));
        }
        (settings, ignored)
    }

    /// A file's text with one setting changed, given as a path like `glass.backdrop`. Everything else in it stays.
    pub fn edit(text: &str, path: &str, value: Value) -> Result<String, String> {
        let mut document = match text.trim_start_matches('\u{feff}') {
            "" => Value::Object(Map::new()),
            text => serde_json::from_str(text)
                .map_err(|error| format!("the file isn't JSON: {error}"))?,
        };
        let no_such = || format!("{path}: there's no such setting");
        // Only a file from before can have these.
        if ["bar.groupPlacement", "bar.islandsPosition"].contains(&path) || GONE.contains(&path) {
            return Err(no_such());
        }
        if let Value::Object(given) = document {
            let mut given = without_gone(given);
            by_theme(&mut given);
            by_progress(&mut given);
            by_show(&mut given);
            document = Value::Object(given);
        }
        // A colour is one of the theme that's picked.
        let own = path.strip_prefix("theme.colors.");
        let own = own.filter(|name| !name.contains('.')).map(|name| {
            let preset = Self::read(text).0.theme.preset;
            (preset, name)
        });
        let full = own
            .as_ref()
            .map(|(preset, name)| format!("theme.colors.{preset}.{name}"));
        let path = full.as_deref().unwrap_or(path);
        let value = if path.starts_with("sections.") && value == "auto" {
            true.into()
        } else {
            value
        };
        if virtually_theme(path) {
            let now = Self::read(text).0.theme;
            let mut picked = now.picked();
            if path != "theme.adaptive" {
                let value = value.as_str().unwrap_or_default();
                if path == "theme.preset" && Palette::of(value).is_none() {
                    return Err(format!("{path}: no theme has that name"));
                }
                picked.change(path, value).ok_or_else(no_such)?;
            }
            let Value::Object(all) = &mut document else {
                return Err(no_such());
            };
            let theme = all
                .entry("theme")
                .or_insert_with(|| Value::Object(Map::new()));
            let Value::Object(theme) = theme else {
                return Err(no_such());
            };
            if path == "theme.adaptive" {
                if !value.is_boolean() {
                    return Err(format!("{path}: it's either on or off"));
                }
                theme.insert("adaptive".into(), value);
            }
            let [dark, light] = picked.last;
            for (key, name) in [
                ("preset", picked.preset),
                ("darkBackdropPreset", dark),
                ("lightBackdropPreset", light),
            ] {
                if name.is_empty() {
                    theme.remove(key);
                } else {
                    theme.insert(key.into(), Value::String(name));
                }
            }
            return Ok(serde_json::to_string_pretty(&document).expect("it was JSON before") + "\n");
        }
        let arranging = path.split('.').next() == Some("arrangement");
        if arranging
            && let Value::Object(given) = &document
            && let Some((now, _)) = from_before(given)
        {
            document = Value::Object(now);
        }
        // A colour of one's own goes back to the preset's by leaving the file.
        if value.is_null()
            && let Some((preset, name)) = &own
        {
            if let Some(Value::Object(colors)) = document.pointer_mut("/theme/colors")
                && let Some(Value::Object(of)) = colors.get_mut(preset)
            {
                of.remove(*name);
                if of.is_empty() {
                    colors.remove(preset);
                }
            }
            return Ok(serde_json::to_string_pretty(&document).expect("it was JSON before") + "\n");
        }
        let mut place = &mut document;
        for key in path.split('.') {
            let Value::Object(map) = place else {
                return Err(no_such());
            };
            place = map.entry(key).or_insert_with(|| Value::Object(Map::new()));
        }
        *place = written(path, value);
        let text = serde_json::to_string_pretty(&document).expect("it was JSON before");
        let own = format!("{path}: ");
        // Of what's in it, for places with settings of their own.
        let inside = format!("{path}.");
        match Self::read(&text).1.into_iter().find(|problem| {
            problem.starts_with(&own)
                || problem.starts_with(&inside)
                || (arranging && problem.starts_with("arrangement: "))
        }) {
            Some(problem) => Err(problem),
            None => Ok(text + "\n"),
        }
    }

    /// Whether a value of a widget's settings isn't one it takes.
    fn widget_problem(&self) -> Option<&'static str> {
        registry::specs().into_iter().find_map(|spec| {
            spec.options.iter().find_map(|row| {
                let (key, _) = row.kind.setting()?;
                let value = self.option_of(spec, key);
                if value.is_some_and(|value| row.kind.takes(value)) {
                    return None;
                }
                let why = value.and_then(|value| row.kind.wrong(value));
                Some(why.unwrap_or("it isn't a value this takes"))
            })
        })
    }

    fn problem(&self) -> Option<&'static str> {
        let within = |value: f32, low: f32, high: f32| (low..=high).contains(&value);
        let font = &self.theme.font_family;
        if let Some(problem) = self.widget_problem() {
            return Some(problem);
        }
        if font.chars().count() > 100 || font.chars().any(char::is_control) {
            return Some("that's no name of a font");
        }
        let sides = [
            &self.theme.light_backdrop_preset,
            &self.theme.dark_backdrop_preset,
        ];
        let unknown = |name: &String| theme(name).is_none();
        if unknown(&self.theme.preset) || sides.iter().any(|name| !name.is_empty() && unknown(name))
        {
            Some("no theme has that name")
        } else if let Some(problem) = self.tiling.problem() {
            Some(problem)
        } else if !within(self.glass.tint, 0.0, 1.0) {
            Some("it has to be from 0 to 1")
        } else if !(within(self.bar.height, 24.0, 100.0)
            && within(self.bar.margin, 0.0, 200.0)
            && within(self.bar.group_gap, 0.0, 500.0)
            && within(self.bar.outer_margin_left, 0.0, 2000.0)
            && within(self.bar.outer_margin_right, 0.0, 2000.0)
            && within(self.theme.font_size, 8.0, 32.0)
            && within(self.theme.radius, 0.0, 50.0)
            && [self.bar.hover_opacity, self.theme.adaptive_threshold]
                .iter()
                .all(|percent| within(*percent, 0.0, 100.0)))
        {
            Some("it's out of range")
        } else {
            None
        }
    }

    /// Whether the bar looks the same with other settings, so that it doesn't have to be built again.
    pub fn looks_like(&self, other: &Self) -> bool {
        let mut like = self.clone();
        like.keys = other.keys.clone();
        like.bar = Bar {
            reserve_space: other.bar.reserve_space,
            click_through: other.bar.click_through,
            hover_fade: other.bar.hover_fade,
            hover_opacity: other.bar.hover_opacity,
            hold_focus: other.bar.hold_focus,
            ..like.bar
        };
        like.auto_tiling = other.auto_tiling;
        like.tiling = other.tiling.clone();
        like.live_window_sizes = other.live_window_sizes;
        like.widgets = other.widgets.clone();
        like.updates = other.updates.clone();
        // What's one piece is spaced in another way.
        like == *other && self.joined() == other.joined()
    }

    pub fn theme(&self) -> Theme {
        self.theme_named(&self.theme.preset)
    }

    /// A preset with the owner's colours on it.
    fn theme_named(&self, name: &str) -> Theme {
        let preset = theme(name).expect("checked when it was read");
        match self.theme.colors.get(name) {
            Some(own) => colors::apply(preset, own),
            None => *preset,
        }
    }

    /// The radius of the corners. Two of them fit in the height.
    pub fn radius(&self) -> f32 {
        self.theme.radius.min(self.bar.height / 2.0)
    }

    /// How far an attached island curves out to each side.
    pub fn flare(&self) -> f32 {
        if self.bar.attached {
            self.radius()
        } else {
            0.0
        }
    }

    /// Whether a side of the bar has anything that isn't hidden.
    pub fn has(&self, side: Side) -> bool {
        !seen_sides(&self.arrangement, &self.hidden())[side as usize].is_empty()
    }

    /// Whether anything is at the left or right end of the bar.
    pub fn reaches_sides(&self) -> bool {
        self.has(Side::Left) || self.has(Side::Right)
    }

    /// The item that stays in the center, if it's in one of the groups there.
    pub fn pinned(&self) -> Option<Item> {
        let item = self.bar.pin_to_center?;
        let center = self.arrangement.at(Side::Center);
        self.arrangement.groups()[center]
            .iter()
            .any(|group| group.contains(&item))
            .then_some(item)
    }

    /// Whether `item` is what stays in the center, or is joined with that.
    pub fn is_pinned(&self, item: Item) -> bool {
        let pinned = self.pinned();
        let pair = self.joined().filter(|pair| pair.contains(&item));
        pinned
            .is_some_and(|pinned| pinned == item || pair.is_some_and(|pair| pair.contains(&pinned)))
    }

    /// What `bar.pinToCenter` becomes when this one is pinned or let go, unless it isn't in the center.
    pub fn pin_switched(&self, item: Item) -> Option<serde_json::Value> {
        if self.is_pinned(item) {
            return Some(serde_json::Value::Null);
        }
        let center = self.arrangement.at(Side::Center);
        self.arrangement.groups()[center]
            .iter()
            .any(|group| group.contains(&item))
            .then(|| serde_json::json!(item))
    }

    /// The theme of an island with something light or dark behind it, or nothing known yet.
    pub fn theme_over(&self, light: Option<bool>) -> Theme {
        let picked = self.theme.picked();
        let side = light.filter(|_| self.adapts());
        let side = side.map(|light| light != self.theme.adaptive_invert);
        let name = side.and_then(|light| picked.side(light));
        self.theme_named(name.unwrap_or(&self.theme.preset))
    }

    /// The palette's text colours for something light and for something dark behind: those of its two sides. The owner's
    /// colour counts on a side that's ever shown, and the preset's own on one that isn't, as what was once tried there
    /// and forgotten mustn't turn up. None for a palette with one side.
    pub fn inks(&self) -> Option<(Rgb, Rgb)> {
        let picked = self.theme.picked();
        let text = |light| {
            let name = picked.side(light)?;
            let shown = self.adapts() || name == self.theme.preset;
            let preset = || *theme(name).expect("a palette's");
            Some(
                if shown {
                    self.theme_named(name)
                } else {
                    preset()
                }
                .text,
            )
        };
        self.can_adapt().then(|| text(true).zip(text(false)))?
    }

    /// Whether it goes by what's behind the bar, which only a palette with both sides can.
    pub fn adapts(&self) -> bool {
        self.theme.adaptive && self.can_adapt()
    }

    pub fn can_adapt(&self) -> bool {
        Palette::of(&self.theme.preset).is_some_and(Palette::has_both)
    }
}

/// A file from before has its own colours without the themes they're of: they're those of the theme it has picked.
fn by_theme(given: &mut Map<String, Value>) {
    let Some(Value::Object(all)) = given.get_mut("theme") else {
        return;
    };
    let picked = all.get("preset").and_then(Value::as_str);
    let picked = picked.filter(|name| theme(name).is_some());
    let picked = picked.map_or_else(|| ThemeSettings::default().preset, str::to_owned);
    let Some(Value::Object(colors)) = all.get_mut("colors") else {
        return;
    };
    let loose: Vec<String> = colors
        .iter()
        .filter(|(_, value)| !value.is_object())
        .map(|(name, _)| name.clone())
        .collect();
    for name in loose {
        let value = colors.remove(&name).unwrap_or_default();
        let of = colors
            .entry(picked.clone())
            .or_insert_with(|| Value::Object(Map::new()));
        of[name.as_str()] = value;
    }
}

/// The progress on the flyout was a toggle once, and on it was the bars.
fn by_progress(given: &mut Map<String, Value>) {
    let Some(Value::Object(media)) = given.get_mut("media") else {
        return;
    };
    if let Some(&Value::Bool(on)) = media.get("progressWave") {
        media.remove("progressWave");
        if on {
            media
                .entry("progress")
                .or_insert_with(|| "bars".to_owned().into());
        }
    }
}

/// A section used to show always, only while it fit (`"auto"`), or never. It's on the bar or not now.
fn by_show(given: &mut Map<String, Value>) {
    if let Some(Value::Object(sections)) = given.get_mut("sections") {
        for value in sections.values_mut().filter(|value| *value == "auto") {
            *value = true.into();
        }
    }
}

/// Puts each given value in `all`, one at a time, and takes back those that don't fit.
fn apply(
    all: &mut Value,
    given: &Map<String, Value>,
    // The whole file.
    file: &Map<String, Value>,
    path: &mut Vec<String>,
    ignored: &mut Vec<String>,
) {
    for (key, value) in given {
        path.push(key.clone());
        let pointer = format!(
            "/{}",
            path.iter()
                .map(|k| k.replace('~', "~0").replace('/', "~1"))
                .collect::<Vec<_>>()
                .join("/")
        );
        let name = path.join(".");
        // These have any name, and may be only that of a layout.
        let open = ["tiling.workspaces", "tiling.monitors"]
            .contains(&path[..path.len() - 1].join(".").as_str());
        let named = value
            .is_string()
            .then(|| Map::from_iter([("layout".to_owned(), value.clone())]));
        let own = named.as_ref().or(value.as_object());
        match (all.pointer(&pointer).cloned(), value) {
            // `$window` marks a file that was exported.
            _ if key == "$schema" || key == "$window" => {}
            _ if GONE.contains(&name.as_str()) => {}
            _ if path[..path.len() - 1] == ["theme", "colors"] => match value.as_object() {
                Some(own) if theme(key).is_some() => {
                    for (colour, value) in own {
                        let problem = match value.as_str() {
                            Some(text) => colors::problem(colour, text),
                            None => Some("it has to be a text".into()),
                        };
                        match problem {
                            Some(problem) => ignored.push(format!("{name}.{colour}: {problem}")),
                            None => {
                                all["theme"]["colors"][key.as_str()][colour.as_str()] =
                                    value.clone();
                            }
                        }
                    }
                }
                _ => ignored.push(format!("{name}: no theme has that name")),
            },
            _ if open => match own {
                Some(_) if path[1] == "monitors" && !is_monitor(key) => ignored.push(format!(
                    "{name}: monitors are called `vertical`, `ultrawide` or by their number"
                )),
                None => ignored.push(format!("{name}: it has to be a layout, or an object")),
                Some(own) => {
                    let parent = &pointer[..pointer.rfind('/').expect("it starts with one")];
                    let none = serde_json::to_value(Exception::default()).expect("it's plain data");
                    let map = all.pointer_mut(parent).and_then(Value::as_object_mut);
                    map.expect("it's always there").insert(key.clone(), none);
                    let before = ignored.len();
                    apply(all, own, file, path, ignored);
                    // With nothing right in it, it isn't there.
                    if ignored.len() > before
                        && all.pointer(&pointer)
                            == serde_json::to_value(Exception::default()).ok().as_ref()
                    {
                        let map = all.pointer_mut(parent).and_then(Value::as_object_mut);
                        map.expect("it's always there").remove(key);
                    }
                }
            },
            (None, _) if of_gone(path, value, file) => {}
            (None, _) => ignored.push(format!("{name}: there's no such setting")),
            (Some(Value::Object(_)), Value::Object(inner)) => {
                apply(all, inner, file, path, ignored)
            }
            (Some(before), _) => {
                *all.pointer_mut(&pointer).expect("it was just there") = value.clone();
                let problem = match serde_json::from_value::<Settings>(all.clone()) {
                    Ok(settings) => settings.problem().map(str::to_owned),
                    Err(error) => Some(error.to_string()),
                };
                if let Some(problem) = problem {
                    *all.pointer_mut(&pointer).expect("it was just there") = before;
                    ignored.push(format!("{name}: {problem}"));
                }
            }
        }
        path.pop();
    }
}

/// Built-in widgets that tests name.
#[cfg(test)]
pub mod test_items {
    use super::Item;

    fn named(name: &str) -> Item {
        Item::named(name).expect("it's built in")
    }

    pub fn workspaces() -> Item {
        named("workspaces")
    }

    pub fn clock() -> Item {
        named("clock")
    }

    pub fn media() -> Item {
        named("media")
    }

    pub fn cpu() -> Item {
        named("cpu")
    }

    pub fn memory() -> Item {
        named("memory")
    }

    pub fn disk() -> Item {
        named("disk")
    }

    pub fn battery() -> Item {
        named("battery")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::test_items::cpu;
    use serde_json::json;

    #[test]
    fn a_pin_is_switched_on_what_is_in_the_center_and_what_is_joined_with_it() {
        let text = |pinned: &str| {
            format!(
                r#"{{"bar":{{"pinToCenter":"{pinned}"}},"media":{{"joinClock":true}},"arrangement":{{"left":[["workspaces"]],"middle":[["clock","media"],["volume"]],"right":null}}}}"#
            )
        };
        let item = |name| Item::named(name).unwrap();
        for pinned in ["clock", "media"] {
            let settings = Settings::read(&text(pinned)).0;
            for either in ["clock", "media"] {
                assert!(settings.is_pinned(item(either)));
                assert_eq!(
                    settings.pin_switched(item(either)),
                    Some(serde_json::Value::Null)
                );
            }
            assert!(!settings.is_pinned(item("volume")));
            assert_eq!(settings.pin_switched(item("volume")), Some("volume".into()));
            assert_eq!(settings.pin_switched(item("workspaces")), None);
        }
    }

    #[test]
    fn a_pinned_name_that_is_nowhere_is_said() {
        let (_, ignored) = Settings::read(r#"{"bar":{"pinToCenter":"clokc"}}"#);
        assert_eq!(
            ignored,
            ["bar.pinToCenter: there's no section called `clokc`"]
        );
    }

    #[test]
    fn a_setting_that_is_gone_is_no_mistake() {
        let old = r#"{"workspaces":{"showDirection":false,"showIcons":false}}"#;
        let (settings, ignored) = Settings::read(old);
        assert!(ignored.is_empty(), "{ignored:?}");
        assert_eq!(settings.widgets["workspaces"]["showIcons"], false);
        assert!(Settings::edit(old, "skin", json!("glass")).is_ok());
        assert!(Settings::edit("", "workspaces.showDirection", json!(true)).is_err());
        assert!(Settings::edit("", "sections.tiling", json!(true)).is_err());
    }

    #[test]
    fn the_map_was_a_section_of_its_own() {
        let old = json!({
            "sections": {"tiling": false, "disk": true},
            "bar": {"primaryMonitorOnly": ["tiling", "cpu"], "pinToCenter": "tiling"},
            "arrangement": {"left": [["workspaces", "tiling"], ["tiling"]], "middle": [["clock"], []], "right": null},
        });
        let (settings, ignored) = Settings::read(&old.to_string());
        assert!(ignored.is_empty(), "{ignored:?}");
        assert_eq!(settings.widgets["workspaces"]["showLayout"], false);
        assert!(settings.sections.of_widget("disk"));
        assert_eq!(settings.bar.primary_monitor_only, [cpu()]);
        assert_eq!(settings.pinned(), None);
        assert_eq!(settings.arrangement.counts(), [1, 1, 0]);
        let same = json!([["workspaces"]]);
        assert_eq!(json!(settings.arrangement)["left"], same);
        // Also from before there were groups, and any other change keeps the rest.
        let old = r#"{"arrangement":{"left":["cpu"],"middle":["workspaces","tiling"],"right":[]}}"#;
        assert!(Settings::read(old).1.is_empty());
        let text = Settings::edit(old, "workspaces.showLayout", json!(false)).unwrap();
        let (settings, ignored) = Settings::read(&text);
        assert!(ignored.is_empty() && settings.widgets["workspaces"]["showLayout"] == false);
        assert_eq!(settings.arrangement.groups()[0], [cpu()]);
    }

    #[test]
    fn the_date_has_four_ways() {
        let read = |text: &str| Settings::read(&format!(r#"{{"clock":{{"fullDate":{text}}}}}"#));
        for text in ["true", "false", r#""auto""#, r#""preferred""#] {
            let (settings, ignored) = read(text);
            assert_eq!(
                (
                    settings.widgets["clock"]["fullDate"].to_string().as_str(),
                    ignored.len()
                ),
                (text, 0)
            );
        }
        assert_eq!(read("7").1.len(), 1);
    }

    #[test]
    fn adaptive_text_turns_between_the_palettes_own_colours() {
        let inks = |text: &str| Settings::read(text).0.inks();
        let text = |name: &str| theme(name).unwrap().text;
        let both = Some((text("catppuccin-latte"), text("catppuccin-frappe")));
        // The same from either side of it, whether the islands adapt or not.
        assert_eq!(inks(r#"{"theme":{"preset":"catppuccin-frappe"}}"#), both);
        // The owner's own colour counts only on a side that's shown.
        let own = |adaptive| {
            inks(&format!(
                r##"{{"theme":{{"preset":"nord","adaptive":{adaptive},"colors":{{"nord-light":{{"text":"#102030"}}}}}}}}"##
            ))
        };
        assert_eq!(own(false), Some((text("nord-light"), text("nord"))));
        assert_eq!(own(true), Some((Rgb(0x102030), text("nord"))));
    }

    #[test]
    fn an_island_takes_the_theme_for_what_is_behind_it() {
        let names = |text: &str| {
            let settings = Settings::read(text).0;
            [None, Some(true), Some(false)].map(|light| settings.theme_over(light).name)
        };
        assert_eq!(names("{}"), ["tau"; 3]);
        assert_eq!(
            names(r#"{"theme":{"adaptive":true,"darkBackdropPreset":"nord"}}"#),
            ["nord", "nord-light", "nord"]
        );
        assert_eq!(
            names(r#"{"theme":{"adaptive":true}}"#),
            ["tau", "tau-light", "tau"]
        );
        // Any two could be together once. The dark one counts.
        assert_eq!(
            names(
                r#"{"theme":{"adaptive":true,"preset":"tau","darkBackdropPreset":"catppuccin-frappe","lightBackdropPreset":"rose-pine-dawn"}}"#
            ),
            ["catppuccin-frappe", "catppuccin-latte", "catppuccin-frappe"]
        );
        // One without a light side stays as it is.
        assert_eq!(
            names(r#"{"theme":{"adaptive":true,"preset":"monokai"}}"#),
            ["monokai"; 3]
        );
        let (settings, ignored) =
            Settings::read(r#"{"theme":{"lightBackdropPreset":"nope","adaptiveThreshold":101}}"#);
        assert_eq!((settings, ignored.len()), (Settings::default(), 2));
    }

    #[test]
    fn a_file_from_before_goes_on_with_what_it_showed() {
        let before = r#"{"theme":{"adaptive":true,"preset":"tau","darkBackdropPreset":"catppuccin-mocha","lightBackdropPreset":"catppuccin-latte"}}"#;
        let edit = |text: &str, path, value| Settings::edit(text, path, value).unwrap();
        let theme = |text: &str| Settings::read(text).0.theme;
        let off = theme(&edit(before, "theme.adaptive", json!(false)));
        assert_eq!(
            (off.preset.as_str(), off.adaptive),
            ("catppuccin-mocha", false)
        );
        let nord = theme(&edit(before, "palette.family", json!("nord")));
        assert_eq!((nord.preset.as_str(), nord.adaptive), ("nord", true));
        assert!(nord.dark_backdrop_preset.is_empty() && nord.light_backdrop_preset.is_empty());
        let light = edit(before, "palette.dark", json!("catppuccin-frappe"));
        let light = theme(&edit(&light, "palette.side", json!("light")));
        assert_eq!(light.preset, "catppuccin-latte");
        assert_eq!(light.dark_backdrop_preset, "catppuccin-frappe");
        for (path, value) in [
            ("theme.preset", "x"),
            ("palette.dark", "nord"),
            ("palette.x", ""),
        ] {
            assert!(
                Settings::edit(before, path, json!(value)).is_err(),
                "{path}"
            );
        }
    }

    #[test]
    fn a_partial_file_keeps_the_other_defaults() {
        let (settings, ignored) =
            Settings::read(r#"{"skin":"glass","glass":{"backdrop":"wallpaper"}}"#);
        assert!(ignored.is_empty());
        assert_eq!(
            (settings.skin, settings.glass.backdrop),
            (Skin::Glass, Backdrop::Wallpaper)
        );
        assert_eq!(settings.bar, Bar::default());
    }

    #[test]
    fn a_mistake_is_ignored_and_the_rest_applies() {
        let (settings, ignored) = Settings::read(
            r#"{"theme":{"preset":"nope","fontSize":16},"glass":{"tint":7},"bar":{"height":"tall"},"what":1,"skin":"glass","media":3}"#,
        );
        assert_eq!(ignored.len(), 5, "{ignored:?}");
        assert_eq!(
            (settings.theme.preset.as_str(), settings.theme.font_size),
            ("tau", 16.0)
        );
        assert_eq!((settings.skin, settings.glass.tint), (Skin::Glass, 0.7));
    }

    #[test]
    fn a_broken_file_gives_the_defaults() {
        for text in ["", "{", "[]", "null"] {
            let (settings, ignored) = Settings::read(text);
            assert_eq!((settings, ignored.len()), (Settings::default(), 1));
        }
    }

    #[test]
    fn an_edit_changes_one_setting_and_keeps_the_rest() {
        let text = Settings::edit(
            r#"{"mine":1,"theme":{"radius":12}}"#,
            "theme.preset",
            json!("nord"),
        )
        .unwrap();
        let text = Settings::edit(&text, "media.barArtSpinAll", json!(true)).unwrap();
        let (settings, ignored) = Settings::read(&text);
        assert_eq!(
            (settings.theme.preset.as_str(), settings.theme.radius),
            ("nord", 12.0)
        );
        assert!(json!(settings)["media"]["barArtSpinAll"] == true && text.contains("mine"));
        assert_eq!(ignored, ["mine: there's no such setting"]);
        assert!(Settings::edit("", "skin", json!("glass")).is_ok());
    }

    #[test]
    fn a_built_in_ones_settings_can_be_under_a_name_from_before() {
        let clock = Item::named("clock").and_then(Item::widget).unwrap();
        let (settings, ignored) =
            Settings::read(r#"{"home":{"work":50,"rest":0},"clock":{"showSeconds":true}}"#);
        assert_eq!(ignored.len(), 1, "{ignored:?}");
        assert_eq!(settings.option_of(clock, "home.work"), Some(&json!(50)));
        let all = settings.options_of(clock).unwrap();
        assert!(all["home.work"] == 50 && all["home.rest"] == 5.0 && all["showSeconds"] == true);
        assert_eq!(json!(settings)["home"]["work"], 50);
        // What's always there has no switch.
        assert!(
            !settings.sections.widgets.contains_key("clock")
                && settings.show_of(clock_item()).is_none()
        );
        assert!(settings.sections.on(clock));
    }

    fn clock_item() -> Item {
        Item::named("clock").unwrap()
    }

    #[test]
    fn keys_and_the_pointer_do_not_change_the_look() {
        let start = Settings::default();
        let with = |path: &str, value| Settings::read(&Settings::edit("", path, value).unwrap()).0;
        for (path, value) in [
            ("keys.mute", json!("Ctrl+M")),
            ("bar.clickThrough", json!(true)),
            ("bar.hoverFade", json!("always")),
            ("bar.hoverOpacity", json!(50)),
            ("bar.reserveSpace", json!(true)),
            ("bar.holdFocus", json!(true)),
            ("volume.scrollStep", json!(2)),
            ("power.delay", json!(0)),
            ("limits.count", json!("used")),
            ("autoTiling", json!(true)),
            ("liveWindowSizes", json!(true)),
            ("tiling.layout", json!("grid")),
            ("tiling.workspaces", json!({"1": "rows"})),
        ] {
            assert_ne!(with(path, value.clone()), start, "{path}");
            assert!(with(path, value).looks_like(&start), "{path}");
        }
        assert!(!with("bar.height", json!(30)).looks_like(&start));
        assert!(!with("skin", json!("glass")).looks_like(&start));
    }

    #[test]
    fn a_section_is_on_the_bar_or_not() {
        let (settings, ignored) = Settings::read(
            r#"{"sections":{"cpu":true,"memory":false,"disk":"auto","media":"yes"}}"#,
        );
        assert_eq!(
            (
                settings.sections.of_widget("cpu"),
                settings.sections.of_widget("memory"),
                settings.sections.of_widget("disk")
            ),
            (true, false, true)
        );
        assert_eq!(
            (settings.sections.of_widget("media"), ignored.len()),
            (true, 1)
        );
    }

    #[test]
    fn an_edit_refuses_what_does_not_fit() {
        for (path, value) in [
            ("skin", json!("wood")),
            ("nope", json!(1)),
            ("a/b~c", json!(1)),
            ("skin.x", json!(1)),
            ("bar", json!(3)),
            ("limits.file", json!("x.json")),
            ("tiling.layout", json!("off")),
            ("tiling.workspaces.1", json!("nope")),
            ("tiling.workspaces", json!({"1": {"master": {"size": 5}}})),
            ("tiling.monitors.0", json!("rows")),
            ("limits.address", json!("http://example.com")),
            ("clock.calendars", json!("https://a.example/b.ics; c.ics")),
        ] {
            assert!(
                Settings::edit(r#"{"skin":"glass"}"#, path, value).is_err(),
                "{path}"
            );
        }
        assert!(Settings::edit("{", "skin", json!("glass")).is_err());
    }

    #[test]
    fn invert_behavior_takes_the_other_side() {
        let with = |invert| {
            let text = format!(
                r#"{{"theme":{{"preset":"nord","adaptive":true,"adaptiveInvert":{invert}}}}}"#
            );
            let settings = Settings::read(&text).0;
            [false, true].map(|light| settings.theme_over(Some(light)).name)
        };
        assert_eq!(with(false), ["nord", "nord-light"]);
        assert_eq!(with(true), ["nord-light", "nord"]);
    }
}
