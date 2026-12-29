//! The settings, in one JSON file. Names follow neosoft's where it has the same setting, so that its exports can be
//! imported later. A value that isn't valid is ignored, and everything else still applies.

pub use crate::arrangement::Arrangement;
use crate::arrangement::{Side, from_before, without_gone, written};
use crate::hidden::seen_sides;
use crate::{
    color::theme,
    colors::{self, Colors},
    events,
    home::Home,
    keys::Bound,
    limits,
    presets::Theme,
    tiling::{Exception, Tiling, is_monitor},
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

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
    Gradient { Top, Bottom, Solid, #[default] Disabled }
);
choice!(
    /// From the outer end of one island to that of the other, margins aside, or over the whole width.
    BackgroundSpan { #[default] Groups, Widget }
);
choice!(
    /// When an island fades under the pointer, to see what's behind it.
    HoverFade { Off, #[default] Clickthrough, Always }
);
choice!(
    /// Where the covers are on the flyout: in place of the app's icon, as tall as the texts, or behind all of it.
    AlbumArt { Off, Small, Large, #[default] Background }
);
choice!(WorkspaceStyle {
    Keys,
    Track,
    #[default]
    String,
    Solid
});
choice!(
    /// Where the cover shows in full, fading out from there.
    BarArt { Off, Left, #[default] Right, Center, Full }
);
choice!(
    /// What can be arranged on the bar.
    Item { #[default] Workspaces, Clock, Media, Volume, Network, Cpu, Memory, Disk, Battery, Weather, Keyboard, Tray, Limits, Power, Gear }
);
choice!(
    /// How the media controls look.
    MediaStyle {
        /// In a pill, with the progress around play.
        Pill,
        /// Only play, until the pointer is there.
        Tucked,
        /// All of it in a capsule that fills up as the track plays.
        Capsule,
        /// Only the title, until the pointer is there.
        #[default] Modern,
        /// None at all: they're on the flyout.
        Off,
    }
);
choice!(
    /// Where the clock has a dot, to set it apart from what's next to it.
    Dot { #[default] None, Before, After, Both }
);
choice!(
    /// Where the calendar starts a week. `Auto` is as Windows is set.
    FirstDay { #[default] Auto, Monday, Sunday, Saturday }
);
choice!(NetworkUnits {
    #[default]
    Bytes,
    Bits
});
choice!(TemperatureUnit {
    #[default]
    Celsius,
    Fahrenheit
});
choice!(KeyboardFormat {
    /// Like `EN`.
    #[default]
    Language,
    /// Like `en-US`.
    Layout
});
choice!(
    /// What the numbers and rings of limits are about.
    LimitCount { #[default] Left, Used }
);
choice!(Animations {
    All,
    #[default]
    Interactive,
    None
});

/// `true`, `false`, or `"auto"` for whatever fits best: a section shows while there's room, and the clock follows Windows.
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

/// Whether the date is beside the time: `true`, `false`, `"auto"` for while nothing else needs the room, or `"preferred"` for
/// as long as there's any.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Date {
    #[default]
    Auto,
    Preferred,
    Always,
    Never,
}

impl Serialize for Date {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        match self {
            Date::Auto => to.serialize_str("auto"),
            Date::Preferred => to.serialize_str("preferred"),
            date => to.serialize_bool(*date == Date::Always),
        }
    }
}

impl<'de> Deserialize<'de> for Date {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        match Value::deserialize(from)? {
            Value::Bool(true) => Ok(Date::Always),
            Value::Bool(false) => Ok(Date::Never),
            Value::String(text) if text == "auto" => Ok(Date::Auto),
            Value::String(text) if text == "preferred" => Ok(Date::Preferred),
            _ => Err(serde::de::Error::custom(
                "it has to be true, false, \"auto\" or \"preferred\"",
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
    /** How opaque the tint over the backdrop is. */
    tint: f32 = 0.55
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
    background_span: BackgroundSpan = BackgroundSpan::Groups,
    /// `all`, `primary`, or a name like `\\.\DISPLAY2`.
    monitor: String = "all".into(),
    /// What only the main monitor's bar has, when there's more than one bar.
    primary_monitor_only: Vec<Item> = vec![Item::Network, Item::Media, Item::Volume],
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
    /// Each island takes one of these two by how light it is behind it.
    adaptive: bool = false,
    adaptive_by: AdaptiveBy = AdaptiveBy::Group,
    light_backdrop_preset: String = "catppuccin-latte".into(),
    dark_backdrop_preset: String = "catppuccin-mocha".into(),
    /** From how light on it counts as light, in percent. */
    adaptive_threshold: f32 = 50.0,
    /// Colours on top of the preset, by neosoft's names.
    colors: Colors = Colors::new(),
    /// An installed font, or empty for Figtree.
    font_family: String = String::new(),
    font_size: f32 = 14.0,
    radius: f32 = 20.0
});
group!(Workspaces {
    style: WorkspaceStyle = WorkspaceStyle::String,
    /// Narrow buttons. By itself it's when there's no room for wide ones.
    thin_buttons: Show = Show::Auto,
    scroll_to_switch: bool = true,
    dim_empty: bool = true,
    /// The icons of the shown workspace's windows, beside the workspaces.
    show_icons: bool = true,
    /// A click on one of those goes to its window.
    click_to_focus: bool = true,
    /// The buttons. Without them the rest stays.
    show_names: bool = true,
    /// The map of the windows, which picks a layout.
    show_layout: bool = true,
    /// A sign while GlazeWM leaves windows alone.
    show_paused: bool = true,
});
group!(Clock {
    /// 24 hours, or 12, or as Windows is set.
    use24h: Show = Show::Auto,
    show_seconds: bool = false,
    full_date: Date = Date::Auto,
    dot: Dot = Dot::None,
    first_day: FirstDay = FirstDay::Auto,
    /// ISO weeks, on the calendar.
    week_numbers: bool = true,
    /// Whose events are on it: addresses and files of iCalendar, separated by semicolons.
    calendars: String = String::new(),
});
group!(Media {
    style: MediaStyle = MediaStyle::Modern,
    equalizer: bool = true,
    live_equalizer: bool = true,
    /// The icon of what's playing, before the title.
    app_icon: bool = true,
    /// The wheel goes through the players, when there's more than one.
    scroll_sessions: bool = true,
    album_art: AlbumArt = AlbumArt::Background,
    /// The progress on the flyout as a wave.
    progress_wave: bool = false,
    bar_art: BarArt = BarArt::Right,
    bar_art_spin: bool = true,
    /// Spins it for videos too, and not only for music.
    bar_art_spin_all: bool = false,
    /// One piece with the clock while they're beside each other, with the cover behind both.
    join_clock: bool = false,
});
group!(Sections {
    workspaces: Show = Show::Always,
    media: Show = Show::Auto,
    volume: Show = Show::Auto,
    network: Show = Show::Auto,
    cpu: Show = Show::Auto,
    memory: Show = Show::Auto,
    disk: Show = Show::Never,
    battery: Show = Show::Auto,
    weather: Show = Show::Auto,
    keyboard: Show = Show::Never,
    /// Takes over a part of Windows.
    tray: Show = Show::Never,
    limits: Show = Show::Auto,
    power: Show = Show::Auto,
});
group!(Cpu {
    /** The percentage from which it's in its warning colour. */
    high_usage: f32 = 80.0
});
group!(Memory {
    high_usage: f32 = 80.0
});
group!(Disk {
    mount_point: String = "C:\\".into(),
    high_usage: f32 = 90.0
});
group!(Battery {
    mid_charge: f32 = 50.0,
    low_charge: f32 = 20.0
});
group!(Network {
    units: NetworkUnits = NetworkUnits::Bytes,
    /** Slower than this many KiB/s is dimmed. */
    dim_below: f32 = 4.0
});
group!(Volume {
    /** What one step of the wheel does, in percent. */
    scroll_step: f32 = 5.0,
    /** The slider of the device in use is a wave, and not a thick one. */
    wave: bool = false
});
group!(Weather {
    /// A city, or coordinates. Nothing is asked for while it's empty and `find_by_ip` is off.
    place: String = String::new(),
    /// Lets geojs.io say where this PC's address on the internet is, while no place is set.
    find_by_ip: bool = false,
    unit: TemperatureUnit = TemperatureUnit::Celsius
});
group!(Keyboard {
    format: KeyboardFormat = KeyboardFormat::Language
});
group!(Limits {
    count: LimitCount = LimitCount::Left,
    /** Up to what's left in percent it stands out. */
    low: f32 = 20.0,
    /// Whether to read what these programs keep about their limits.
    claude_app: bool = true,
    codex: bool = true,
    /// The owner's own, as JSON. The address is asked every few minutes while something shows it.
    file: String = String::new(),
    address: String = String::new(),
});
group!(Tray {
    /// The names of icons, see `tray::keys`: those on the bar, and the order of all.
    pinned: Vec<String> = Vec::new(),
    order: Vec<String> = Vec::new(),
    /** For icons that are all black or all white. */
    invert_icons: bool = false,
});
group!(Power {
    /** How many seconds restarting and shutting down wait, during which they can be cancelled. 0 doesn't. */
    delay: f32 = 60.0
});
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
    workspaces: Workspaces = Workspaces::default(),
    clock: Clock = Clock::default(),
    media: Media = Media::default(),
    volume: Volume = Volume::default(),
    network: Network = Network::default(),
    cpu: Cpu = Cpu::default(),
    memory: Memory = Memory::default(),
    disk: Disk = Disk::default(),
    battery: Battery = Battery::default(),
    weather: Weather = Weather::default(),
    keyboard: Keyboard = Keyboard::default(),
    tray: Tray = Tray::default(),
    limits: Limits = Limits::default(),
    power: Power = Power::default(),
    home: Home = Home::default(),
    /// Has GlazeWM keep the windows of each workspace in a layout.
    auto_tiling: bool = false,
    tiling: Tiling = Tiling::default(),
    /// Hears of windows that are resized, which only newer versions of GlazeWM say.
    live_window_sizes: bool = false,
    updates: Updates = Updates::default(),
    performance: Performance = Performance::default(),
    keys: Keys = Keys::default(),
});

impl Keyboard {
    /// How a layout like `en-US` is written.
    pub fn name(&self, layout: &str) -> String {
        match self.format {
            KeyboardFormat::Layout => layout.into(),
            KeyboardFormat::Language => layout.split('-').next().unwrap_or_default().to_uppercase(),
        }
    }
}

/// Settings there used to be. A file from before can still have them, and nothing is wrong with it then.
const GONE: [&str; 5] = [
    "bar.tips",
    "workspaces.showDirection",
    "sections.tiling",
    "sections.home",
    "keys.openHome",
];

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
        let (given, mut ignored) = from_before(&given).unwrap_or((given, Vec::new()));
        apply(&mut all, &given, &mut Vec::new(), &mut ignored);
        let mut settings: Self = serde_json::from_value(all).expect("each value was tried");
        // Only all parts together say how many groups there are.
        let problem = settings.arrangement.repair();
        ignored.extend(problem.map(|problem| format!("arrangement: {problem}")));
        // Nor whether colours point back at each other.
        ignored.extend(colors::repair(&mut settings.theme.colors));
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
            document = Value::Object(without_gone(given));
        }
        let arranging = path.split('.').next() == Some("arrangement");
        if arranging
            && let Value::Object(given) = &document
            && let Some((now, _)) = from_before(given)
        {
            document = Value::Object(now);
        }
        // A colour of one's own goes back to the preset's by leaving the file.
        if value.is_null() && path.starts_with("theme.colors.") {
            let colors = document.pointer_mut("/theme/colors");
            if let Some(Value::Object(colors)) = colors {
                colors.remove(&path["theme.colors.".len()..]);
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

    fn problem(&self) -> Option<&'static str> {
        let within = |value: f32, low: f32, high: f32| (low..=high).contains(&value);
        let font = &self.theme.font_family;
        if font.chars().count() > 100 || font.chars().any(char::is_control) {
            return Some("that's no name of a font");
        }
        let presets = [
            &self.theme.preset,
            &self.theme.light_backdrop_preset,
            &self.theme.dark_backdrop_preset,
        ];
        if presets.iter().any(|name| theme(name).is_none()) {
            Some("no theme has that name")
        } else if let Err(problem) = limits::path(&self.limits.file) {
            Some(problem)
        } else if let Err(problem) = limits::address(&self.limits.address) {
            Some(problem)
        } else if let Err(problem) = events::sources(&self.clock.calendars) {
            Some(problem)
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
            && [
                self.cpu.high_usage,
                self.memory.high_usage,
                self.disk.high_usage,
                self.battery.mid_charge,
                self.battery.low_charge,
                self.limits.low,
                self.bar.hover_opacity,
                self.theme.adaptive_threshold,
            ]
            .iter()
            .all(|percent| within(*percent, 0.0, 100.0))
            && within(self.volume.scroll_step, 1.0, 100.0)
            && within(self.power.delay, 0.0, 86400.0)
            && [self.home.work, self.home.rest, self.home.long_rest]
                .iter()
                .all(|minutes| within(*minutes, 0.01, 1440.0))
            && within(self.home.rounds, 1.0, 100.0)
            && self.network.dim_below >= 0.0)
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
        like.volume = other.volume.clone();
        like.power = other.power.clone();
        like.limits = other.limits.clone();
        like.tray = other.tray.clone();
        like.home = other.home.clone();
        like.updates = other.updates.clone();
        like.clock = Clock {
            first_day: other.clock.first_day,
            week_numbers: other.clock.week_numbers,
            ..like.clock
        };
        like.media = Media {
            album_art: other.media.album_art,
            progress_wave: other.media.progress_wave,
            ..like.media
        };
        like == *other
    }

    pub fn theme(&self) -> Theme {
        self.theme_named(&self.theme.preset)
    }

    /// A preset with the owner's colours on it.
    fn theme_named(&self, name: &str) -> Theme {
        let preset = theme(name).expect("checked when it was read");
        colors::apply(preset, &self.theme.colors)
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

    /// The theme of an island with something light or dark behind it, or nothing known yet.
    pub fn theme_over(&self, light: Option<bool>) -> Theme {
        let name = match light.filter(|_| self.theme.adaptive) {
            None => &self.theme.preset,
            Some(true) => &self.theme.light_backdrop_preset,
            Some(false) => &self.theme.dark_backdrop_preset,
        };
        self.theme_named(name)
    }
}

/// Puts each given value in `all`, one at a time, and takes back those that don't fit.
fn apply(
    all: &mut Value,
    given: &Map<String, Value>,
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
            _ if path[..path.len() - 1] == ["theme", "colors"] => {
                let problem = match value.as_str() {
                    Some(text) => colors::problem(key, text),
                    None => Some("it has to be a text".into()),
                };
                match problem {
                    Some(problem) => ignored.push(format!("{name}: {problem}")),
                    None => all["theme"]["colors"][key.as_str()] = value.clone(),
                }
            }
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
                    apply(all, own, path, ignored);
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
            (None, _) => ignored.push(format!("{name}: there's no such setting")),
            (Some(Value::Object(_)), Value::Object(inner)) => apply(all, inner, path, ignored),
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_setting_that_is_gone_is_no_mistake() {
        let old = r#"{"workspaces":{"showDirection":false,"showIcons":false}}"#;
        let (settings, ignored) = Settings::read(old);
        assert!(ignored.is_empty(), "{ignored:?}");
        assert!(!settings.workspaces.show_icons);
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
        assert!(!settings.workspaces.show_layout);
        assert_eq!(settings.sections.disk, Show::Always);
        assert_eq!(settings.bar.primary_monitor_only, [Item::Cpu]);
        assert_eq!(settings.pinned(), None);
        assert_eq!(settings.arrangement.counts(), [1, 1, 0]);
        let same = json!([["workspaces"]]);
        assert_eq!(json!(settings.arrangement)["left"], same);
        // Also from before there were groups, and any other change keeps the rest.
        let old = r#"{"arrangement":{"left":["cpu"],"middle":["workspaces","tiling"],"right":[]}}"#;
        assert!(Settings::read(old).1.is_empty());
        let text = Settings::edit(old, "workspaces.showLayout", json!(false)).unwrap();
        let (settings, ignored) = Settings::read(&text);
        assert!(ignored.is_empty() && !settings.workspaces.show_layout);
        assert_eq!(settings.arrangement.groups()[0], [Item::Cpu]);
    }

    #[test]
    fn a_layout_is_written_short_or_in_full() {
        let long = Keyboard {
            format: KeyboardFormat::Layout,
        };
        assert_eq!(Keyboard::default().name("pt-BR"), "PT");
        assert_eq!(long.name("pt-BR"), "pt-BR");
        assert_eq!(Keyboard::default().name(""), "");
    }

    #[test]
    fn the_date_has_four_ways() {
        let read = |text: &str| Settings::read(&format!(r#"{{"clock":{{"fullDate":{text}}}}}"#));
        for (text, date) in [
            ("true", Date::Always),
            ("false", Date::Never),
            (r#""auto""#, Date::Auto),
            (r#""preferred""#, Date::Preferred),
        ] {
            let (settings, ignored) = read(text);
            assert_eq!((settings.clock.full_date, ignored.len()), (date, 0));
            assert_eq!(serde_json::to_string(&date).unwrap(), text);
        }
        assert_eq!(read("7").1.len(), 1);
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
            ["tau", "catppuccin-latte", "nord"]
        );
        let (settings, ignored) =
            Settings::read(r#"{"theme":{"lightBackdropPreset":"nope","adaptiveThreshold":101}}"#);
        assert_eq!((settings, ignored.len()), (Settings::default(), 2));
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
        assert_eq!((settings.skin, settings.glass.tint), (Skin::Glass, 0.55));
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
        assert!(settings.media.bar_art_spin_all && text.contains("mine"));
        assert_eq!(ignored, ["mine: there's no such setting"]);
        assert!(Settings::edit("", "skin", json!("glass")).is_ok());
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
    fn sections_are_on_off_or_automatic() {
        let (settings, ignored) = Settings::read(
            r#"{"sections":{"cpu":true,"memory":false,"disk":"auto","media":"yes"}}"#,
        );
        assert_eq!(
            (
                settings.sections.cpu,
                settings.sections.memory,
                settings.sections.disk
            ),
            (Show::Always, Show::Never, Show::Auto)
        );
        assert_eq!((settings.sections.media, ignored.len()), (Show::Auto, 1));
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
}
