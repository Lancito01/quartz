//! What the settings window shows. A new setting gets a row here, and nothing else: the window builds itself from this, and a
//! test fails while a setting has none.

use crate::arrangement::Side;
use crate::hidden::{unfinished, unfinished_setting};
use crate::keys::Shortcut;
use crate::presets::{self, Palette};
use crate::screens::ALL;
use crate::settings::{BarArt, Gradient, HoverFade, Item, Settings, Show, Skin, WorkspaceStyle};
use crate::tiling::Layout;
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Puts our command in Claude Code's status line, or takes it out.
    ClaudeCode,
    OpenFile,
    Undo,
    Reset,
    /// Every changed colour of the theme goes back to its own.
    ResetTheme,
    Export,
    Import,
    ImportApply,
    ImportCancel,
    Quit,
    /// Changes to the newer version there is.
    Update,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lines {
    /// What's wrong with the settings file.
    Mistakes,
    /// What the file to import would change.
    Import,
    /// That there's a newer version.
    Update,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Control {
    Toggle,
    /// A switch for whether this is in the list.
    Among(Item),
    /// A switch for whether this is the one in the center.
    Pin(Item),
    /// Values as they're in the file, and their names.
    Choice(&'static [(&'static str, &'static str)]),
    Number {
        min: f64,
        max: f64,
        step: f64,
        unit: Unit,
    },
    /// A tile for each palette.
    Themes,
    /// The dark or the light ones of the palette.
    Shades(bool),
    /// The monitors there are right now.
    Monitors,
    Drives,
    /// A small picture of the bar, to pick a part of or drag it somewhere else.
    Map,
    /// The parts that aren't on the bar, to drag them onto it.
    Hidden,
    /// A key combination, to record or take away.
    Key,
    /// The places that can have a layout of their own: everywhere, the monitors and the workspaces.
    Places,
    /// A switch for whether the picked place has settings of its own. There's none for everywhere.
    Own,
    /// A tile for each layout, with a picture of it.
    Layouts,
    /// A line to type, with what it says while it's empty.
    Text(&'static str),
    Button(Action, &'static str),
    /// A tile for each colour of the theme, to pick the one to change.
    Colors,
    /// Hue from left to right and saturation from the bottom up, for the picked colour.
    Field,
    /// The other colours of the theme, for the picked one to be the same as.
    Refs,
    /// The font in use, which unfolds into all that are installed.
    Fonts,
    /// Text that's only read.
    Lines(Lines),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Pixels,
    /// Of a value from 0 to 1.
    Percent,
    /// Of a value from 0 to 100.
    Points,
    KibPerSecond,
    Seconds,
    /// Of a width to a height.
    Ratio,
    Count,
    Minutes,
}

pub struct Row {
    /// Like `media.barArt`. Buttons have none.
    pub path: &'static str,
    pub label: &'static str,
    pub note: &'static str,
    pub control: Control,
    /// Whether it makes sense with the other settings. `is_shown` knows about the rest.
    shown: fn(&Settings) -> bool,
}

pub struct Group {
    pub title: &'static str,
    /// Shown only while this part is picked on the map.
    pub item: Option<Item>,
    pub rows: &'static [Row],
}

pub struct Page {
    pub id: &'static str,
    pub label: &'static str,
    pub groups: &'static [Group],
}

const fn row(path: &'static str, label: &'static str, note: &'static str, control: Control) -> Row {
    Row {
        path,
        label,
        note,
        control,
        shown: |_| true,
    }
}

const fn only(shown: fn(&Settings) -> bool, row: Row) -> Row {
    Row { shown, ..row }
}

/// The picture of the bar, with a line of help over it.
const fn map(help: &'static str) -> Row {
    row("arrangement", "Bar", help, Map)
}

/// A key for something, named by what it does.
const fn key(shortcut: Shortcut) -> Row {
    row(shortcut.path(), shortcut.name(), "", Key)
}

/// Whether a section is only for the bar of the main monitor.
const fn main_only(item: Item) -> Row {
    only(
        |s| s.bar.monitor == ALL,
        row(
            "bar.primaryMonitorOnly",
            "Only on the main monitor",
            "",
            Control::Among(item),
        ),
    )
}

/// Whether a section stays in the exact center.
const fn pin(item: Item) -> Row {
    row(
        "bar.pinToCenter",
        "Keep it in the center",
        "Of the screen, with the others around it",
        Control::Pin(item),
    )
}

impl Row {
    /// Its value as its control shows it: what's joined is in the center as one, so the switch of either is that of both.
    pub fn seen_as(&self, value: Value, settings: &Settings) -> Value {
        let Control::Pin(item) = self.control else {
            return value;
        };
        let pair = settings.joined().filter(|pair| pair.contains(&item));
        match pair {
            Some(pair) if pair.iter().any(|one| value == json!(one)) => json!(item),
            _ => value,
        }
    }

    /// Whether it does anything with the other settings as they are.
    pub fn is_shown(&self, settings: &Settings) -> bool {
        let there = match self.control {
            Control::Pin(item) | Control::Among(item) if unfinished(item) => false,
            Control::Pin(item) => {
                let with = Settings {
                    bar: crate::settings::Bar {
                        pin_to_center: Some(item),
                        ..settings.bar.clone()
                    },
                    ..settings.clone()
                };
                with.pinned().is_some()
            }
            _ => true,
        };
        there && !unfinished_setting(self.path) && (self.shown)(settings)
    }
}

/// Whether the palette has several of a side that shows.
fn offers_shades(settings: &Settings, light: bool) -> bool {
    let picked = settings.theme.picked();
    let several = Palette::of(&picked.preset)
        .is_some_and(|palette| palette.sides()[usize::from(light)].len() > 1);
    several && (settings.adapts() || picked.is_light() == light)
}

/// Settings of the palette that can't be changed as things are, and why.
pub fn off(settings: &Settings) -> Vec<(&'static str, &'static str)> {
    let one = "This palette has only one side, so there's nothing to change to";
    match (settings.can_adapt(), settings.adapts()) {
        (false, _) => vec![(presets::SIDE, one), ("theme.adaptive", one)],
        (true, true) => vec![(
            presets::SIDE,
            "Adaptive picks this by what's behind the bar",
        )],
        (true, false) => Vec::new(),
    }
}

fn has_workspaces(settings: &Settings) -> bool {
    settings.sections.workspaces != Show::Never
}

/// Whether their buttons are there.
fn has_names(settings: &Settings) -> bool {
    has_workspaces(settings) && settings.workspaces.show_names
}

/// Whether the space at this side of the bar does anything.
fn has_margin(settings: &Settings, side: Side) -> bool {
    let bar = &settings.bar;
    settings.has(side)
        || bar.gradient != Gradient::Disabled
        // The center is between the two spaces then.
        || (centers(settings) && !bar.keep_middle_centered)
}

/// Whether something is in the center, with something else at a side.
fn centers(settings: &Settings) -> bool {
    settings.has(Side::Center) && settings.reaches_sides()
}

const fn pixels(min: f64, max: f64) -> Control {
    Control::Number {
        min,
        max,
        step: 1.0,
        unit: Unit::Pixels,
    }
}

const fn points(min: f64, max: f64, step: f64) -> Control {
    Control::Number {
        min,
        max,
        step,
        unit: Unit::Points,
    }
}

const fn minutes(max: f64) -> Control {
    Control::Number {
        min: 1.0,
        max,
        step: 1.0,
        unit: Unit::Minutes,
    }
}

/// Whether the windows are wanted in places of a layout.
fn is_fixed(settings: &Settings) -> bool {
    settings.tiling.layout.is_fixed()
}

use Control::{Button, Choice, Drives, Key, Map, Monitors, Number, Shades, Text, Themes, Toggle};

pub const PAGES: &[Page] = &[
    Page {
        id: "appearance",
        label: "Appearance",
        groups: &[
            Group {
                title: "Material",
                item: None,
                rows: &[
                    row(
                        "skin",
                        "Material",
                        "",
                        Choice(&[("glass", "Glass"), ("solid", "Solid")]),
                    ),
                    only(
                        |s| s.skin == Skin::Glass,
                        row(
                            "glass.backdrop",
                            "Behind the glass",
                            "Live shows the windows behind the bar",
                            Choice(&[("live", "Live"), ("wallpaper", "Wallpaper")]),
                        ),
                    ),
                    only(
                        |s| s.skin == Skin::Glass,
                        row(
                            "glass.tint",
                            "Tint",
                            "From clear glass to the palette's own colour. More is easier to read",
                            Number {
                                min: 0.0,
                                max: 1.0,
                                step: 0.05,
                                unit: Unit::Percent,
                            },
                        ),
                    ),
                ],
            },
            Group {
                title: "Color palette",
                item: None,
                rows: &[
                    row(presets::FAMILY, "Palette", "", Themes),
                    row(
                        presets::SIDE,
                        "Appearance",
                        "",
                        Choice(&[("dark", "Dark"), ("light", "Light")]),
                    ),
                    only(
                        |s| offers_shades(s, false),
                        row(presets::DARK, "Dark variant", "", Shades(false)),
                    ),
                    only(
                        |s| offers_shades(s, true),
                        row(presets::LIGHT, "Light variant", "", Shades(true)),
                    ),
                    row(
                        "theme.adaptive",
                        "Adaptive",
                        "Light or dark by what's behind the bar",
                        Toggle,
                    ),
                    only(
                        Settings::adapts,
                        row(
                            "theme.adaptiveBy",
                            "Adapts",
                            "The whole bar goes by the average behind its groups",
                            Choice(&[("group", "Each group"), ("bar", "Whole bar")]),
                        ),
                    ),
                    only(
                        Settings::adapts,
                        row(
                            "theme.adaptiveThreshold",
                            "Light from",
                            "How light it has to be to count as light",
                            points(0.0, 100.0, 5.0),
                        ),
                    ),
                    only(
                        Settings::adapts,
                        row(
                            "theme.adaptiveInvert",
                            "Invert behavior",
                            "Dark when it's light behind, and light when it's dark",
                            Toggle,
                        ),
                    ),
                ],
            },
            Group {
                title: "Text and shape",
                item: None,
                rows: &[
                    row("theme.fontFamily", "Font", "", Control::Fonts),
                    row("theme.fontSize", "Text size", "", pixels(8.0, 32.0)),
                    row("theme.radius", "Roundness", "", pixels(0.0, 50.0)),
                ],
            },
            // The rows after the colours are only there while one is picked.
            Group {
                title: "Colours",
                item: None,
                rows: &[
                    row("theme.colors", "Colours", "", Control::Colors),
                    row("colour.field", "Hue and saturation", "", Control::Field),
                    row(
                        "colour.light",
                        "Lightness",
                        "",
                        Number {
                            min: 0.0,
                            max: 100.0,
                            step: 1.0,
                            unit: Unit::Points,
                        },
                    ),
                    row(
                        "colour.hex",
                        "Code",
                        "A hex code, or another colour's name",
                        Control::Text("#rrggbb"),
                    ),
                    row("colour.refs", "Same as", "", Control::Refs),
                    row(
                        "colors.reset",
                        "",
                        "",
                        Button(Action::ResetTheme, "Reset theme to default values"),
                    ),
                ],
            },
            Group {
                title: "Movement",
                item: None,
                rows: &[row(
                    "performance.animations",
                    "Animations",
                    "None saves the most power",
                    Choice(&[
                        ("all", "All"),
                        ("interactive", "Interactive"),
                        ("none", "None"),
                    ]),
                )],
            },
        ],
    },
    Page {
        id: "sections",
        label: "Sections",
        groups: &[
            Group {
                title: "",
                item: None,
                rows: &[map(
                    "Click a part, or drag it. Between groups it starts its own. Groups go by the line on them",
                )],
            },
            Group {
                title: "Hidden",
                item: None,
                rows: &[row("hidden.sections", "Hidden", "", Control::Hidden)],
            },
            Group {
                title: "Workspaces",
                item: Some(Item::Workspaces),
                rows: &[
                    row("sections.workspaces", "Show", "", Choice(SHOW)),
                    only(
                        has_workspaces,
                        row(
                            "workspaces.showNames",
                            "Workspace numbers and names",
                            "Off, the rest stays: the map, signs and icons",
                            Toggle,
                        ),
                    ),
                    only(
                        has_names,
                        row(
                            "workspaces.style",
                            "Style",
                            "",
                            Choice(&[
                                ("keys", "Keys"),
                                ("track", "Track"),
                                ("string", "String"),
                                ("solid", "Solid"),
                            ]),
                        ),
                    ),
                    only(
                        |s| has_names(s) && s.workspaces.style != WorkspaceStyle::String,
                        row(
                            "workspaces.thinButtons",
                            "Narrow buttons",
                            "",
                            Choice(&[
                                ("auto", "If it's tight"),
                                ("true", "Always"),
                                ("false", "Never"),
                            ]),
                        ),
                    ),
                    only(
                        has_workspaces,
                        row("workspaces.scrollToSwitch", "Scroll to switch", "", Toggle),
                    ),
                    only(
                        has_names,
                        row("workspaces.dimEmpty", "Dim empty ones", "", Toggle),
                    ),
                    only(
                        has_workspaces,
                        row(
                            "workspaces.showIcons",
                            "Icons of the open windows",
                            "Of the workspace you see",
                            Toggle,
                        ),
                    ),
                    only(
                        |s| has_workspaces(s) && s.workspaces.show_icons,
                        row(
                            "workspaces.clickToFocus",
                            "Click an icon to go to its window",
                            "",
                            Toggle,
                        ),
                    ),
                    only(
                        has_workspaces,
                        row(
                            "workspaces.showLayout",
                            "Map of the windows",
                            "A click on it opens the layouts",
                            Toggle,
                        ),
                    ),
                    only(
                        has_workspaces,
                        row(
                            "workspaces.showPaused",
                            "Sign while GlazeWM is paused",
                            "",
                            Toggle,
                        ),
                    ),
                    pin(Item::Workspaces),
                ],
            },
            Group {
                title: "Clock",
                item: Some(Item::Clock),
                rows: &[
                    row(
                        "clock.use24h",
                        "Hours",
                        "",
                        Choice(&[("auto", "Like Windows"), ("true", "24"), ("false", "12")]),
                    ),
                    row("clock.showSeconds", "Seconds", "", Toggle),
                    row(
                        "clock.fullDate",
                        "Date",
                        "",
                        Choice(&[
                            ("auto", "If it fits"),
                            ("preferred", "Before others"),
                            ("true", "Always"),
                            ("false", "Never"),
                        ]),
                    ),
                    row(
                        "clock.dot",
                        "Dot",
                        "",
                        Choice(&[
                            ("none", "None"),
                            ("before", "Before"),
                            ("after", "After"),
                            ("both", "Both"),
                        ]),
                    ),
                    row(
                        "clock.firstDay",
                        "Week starts",
                        "On the calendar that a click on the clock opens",
                        Choice(&[
                            ("auto", "Like Windows"),
                            ("monday", "Monday"),
                            ("sunday", "Sunday"),
                            ("saturday", "Saturday"),
                        ]),
                    ),
                    row(
                        "clock.weekNumbers",
                        "Week numbers on the calendar",
                        "",
                        Toggle,
                    ),
                    row(
                        "clock.calendars",
                        "Your calendars",
                        ".ics addresses or files, with ; between them. Read every half hour",
                        Text("https://"),
                    ),
                    pin(Item::Clock),
                    main_only(Item::Clock),
                ],
            },
            Group {
                title: "Clock panel",
                item: Some(Item::Clock),
                rows: &[
                    row("home.player", "Player", "While something plays", Toggle),
                    row(
                        "home.events",
                        "Next event on the bar",
                        "Beside the time, in the hour before it",
                        Toggle,
                    ),
                    row("home.timer", "Timers", "", Toggle),
                    row("home.focus", "Focus", "Rounds of work and breaks", Toggle),
                    row("home.todo", "To-do list", "", Toggle),
                    row(
                        "home.sound",
                        "Sound",
                        "When a timer or round ends, or an event begins",
                        Toggle,
                    ),
                    row(
                        "home.capture",
                        "Microphone and camera in use",
                        "A sign beside the time, and by whom on the panel",
                        Toggle,
                    ),
                    only(
                        |s| s.home.capture,
                        row(
                            "home.captureQuiet",
                            "No sign for",
                            "Programs that always listen, with ; between them",
                            Text("Discord; Wave Link"),
                        ),
                    ),
                    only(
                        |s| s.home.focus,
                        row("home.work", "Work", "", minutes(120.0)),
                    ),
                    only(
                        |s| s.home.focus,
                        row("home.rest", "Break", "", minutes(60.0)),
                    ),
                    only(
                        |s| s.home.focus,
                        row("home.longRest", "Long break", "", minutes(90.0)),
                    ),
                    only(
                        |s| s.home.focus,
                        row(
                            "home.rounds",
                            "Rounds until the long break",
                            "",
                            Number {
                                min: 1.0,
                                max: 12.0,
                                step: 1.0,
                                unit: Unit::Count,
                            },
                        ),
                    ),
                    only(
                        |s| s.home.focus,
                        row(
                            "home.keepGoing",
                            "Start the next round by itself",
                            "If not, it waits after each break",
                            Toggle,
                        ),
                    ),
                ],
            },
            Group {
                title: "Media",
                item: Some(Item::Media),
                rows: &[
                    row("sections.media", "Show", "", Choice(SHOW)),
                    row(
                        "media.style",
                        "Controls",
                        "",
                        Choice(&[
                            ("pill", "Pill"),
                            ("tucked", "Tucked"),
                            ("capsule", "Capsule"),
                            ("modern", "Modern"),
                            ("off", "Off"),
                        ]),
                    ),
                    row("media.appIcon", "Icon of the player", "", Toggle),
                    row(
                        "media.scrollSessions",
                        "Scroll to switch players",
                        "While more than one has something to play",
                        Toggle,
                    ),
                    row(
                        "media.albumArt",
                        "Cover in the player",
                        "",
                        Choice(&[
                            ("off", "Off"),
                            ("small", "Small"),
                            ("large", "Large"),
                            ("background", "Behind"),
                        ]),
                    ),
                    row(
                        "media.progressWave",
                        "Progress in the player as a wave",
                        "",
                        Toggle,
                    ),
                    row("media.equalizer", "Equalizer", "", Toggle),
                    only(
                        |s| s.media.equalizer,
                        row(
                            "media.liveEqualizer",
                            "Follow the sound",
                            "Only of the app that's playing",
                            Toggle,
                        ),
                    ),
                    row(
                        "media.barArt",
                        "Cover",
                        "Where it shows in full, fading out from there",
                        Choice(&[
                            ("off", "Off"),
                            ("left", "Left"),
                            ("center", "Center"),
                            ("right", "Right"),
                            ("full", "Full"),
                        ]),
                    ),
                    only(
                        |s| s.media.bar_art != BarArt::Off,
                        row(
                            "media.barArtSpin",
                            "Spin the cover",
                            "While music plays",
                            Toggle,
                        ),
                    ),
                    only(
                        |s| s.media.bar_art != BarArt::Off && s.media.bar_art_spin,
                        row("media.barArtSpinAll", "Spin it for videos too", "", Toggle),
                    ),
                    only(
                        Settings::can_join,
                        row(
                            "media.joinClock",
                            "Joined with the clock",
                            "One piece, with the cover behind both",
                            Toggle,
                        ),
                    ),
                    pin(Item::Media),
                    main_only(Item::Media),
                ],
            },
            Group {
                title: "Volume",
                item: Some(Item::Volume),
                rows: &[
                    row("sections.volume", "Show", "", Choice(SHOW)),
                    only(
                        |s| s.sections.volume != Show::Never,
                        row(
                            "volume.scrollStep",
                            "One step of the wheel",
                            "",
                            points(1.0, 20.0, 1.0),
                        ),
                    ),
                    row("volume.wave", "Volume in its flyout as a wave", "", Toggle),
                    pin(Item::Volume),
                    main_only(Item::Volume),
                ],
            },
            Group {
                title: "Network",
                item: Some(Item::Network),
                rows: &[
                    row("sections.network", "Show", "", Choice(SHOW)),
                    only(
                        |s| s.sections.network != Show::Never,
                        row(
                            "network.units",
                            "Rates in",
                            "",
                            Choice(&[("bytes", "Bytes"), ("bits", "Bits")]),
                        ),
                    ),
                    only(
                        |s| s.sections.network != Show::Never,
                        row(
                            "network.dimBelow",
                            "Dim below",
                            "",
                            Number {
                                min: 0.0,
                                max: 100.0,
                                step: 1.0,
                                unit: Unit::KibPerSecond,
                            },
                        ),
                    ),
                    pin(Item::Network),
                    main_only(Item::Network),
                ],
            },
            Group {
                title: "Processor",
                item: Some(Item::Cpu),
                rows: &[
                    row("sections.cpu", "Show", "", Choice(SHOW)),
                    only(
                        |s| s.sections.cpu != Show::Never,
                        row("cpu.highUsage", "Warn from", "", points(0.0, 100.0, 5.0)),
                    ),
                    pin(Item::Cpu),
                    main_only(Item::Cpu),
                ],
            },
            Group {
                title: "Memory",
                item: Some(Item::Memory),
                rows: &[
                    row("sections.memory", "Show", "", Choice(SHOW)),
                    only(
                        |s| s.sections.memory != Show::Never,
                        row("memory.highUsage", "Warn from", "", points(0.0, 100.0, 5.0)),
                    ),
                    pin(Item::Memory),
                    main_only(Item::Memory),
                ],
            },
            Group {
                title: "Disk",
                item: Some(Item::Disk),
                rows: &[
                    row("sections.disk", "Show", "", Choice(SHOW)),
                    only(
                        |s| s.sections.disk != Show::Never,
                        row("disk.mountPoint", "Drive", "", Drives),
                    ),
                    only(
                        |s| s.sections.disk != Show::Never,
                        row("disk.highUsage", "Warn from", "", points(0.0, 100.0, 5.0)),
                    ),
                    pin(Item::Disk),
                    main_only(Item::Disk),
                ],
            },
            Group {
                title: "Battery",
                item: Some(Item::Battery),
                rows: &[
                    row(
                        "sections.battery",
                        "Show",
                        "Only on a PC that has one",
                        Choice(SHOW),
                    ),
                    only(
                        |s| s.sections.battery != Show::Never,
                        row(
                            "battery.midCharge",
                            "Middle colour up to",
                            "",
                            points(0.0, 100.0, 5.0),
                        ),
                    ),
                    only(
                        |s| s.sections.battery != Show::Never,
                        row(
                            "battery.lowCharge",
                            "Low colour up to",
                            "",
                            points(0.0, 100.0, 5.0),
                        ),
                    ),
                    pin(Item::Battery),
                    main_only(Item::Battery),
                ],
            },
            Group {
                title: "Weather",
                item: Some(Item::Weather),
                rows: &[
                    row("sections.weather", "Show", "", Choice(SHOW)),
                    only(
                        |s| s.sections.weather != Show::Never,
                        row("weather.place", "Place", "", Text("City or coordinates")),
                    ),
                    only(
                        |s| s.sections.weather != Show::Never,
                        row(
                            "weather.findByIp",
                            "Find it by IP address",
                            "Asks geojs.io where your address is, while no place is set",
                            Toggle,
                        ),
                    ),
                    only(
                        |s| s.sections.weather != Show::Never,
                        row(
                            "weather.unit",
                            "Unit",
                            "Weather data by Open-Meteo.com",
                            Choice(&[("celsius", "Celsius"), ("fahrenheit", "Fahrenheit")]),
                        ),
                    ),
                    pin(Item::Weather),
                    main_only(Item::Weather),
                ],
            },
            Group {
                title: "Keyboard layout",
                item: Some(Item::Keyboard),
                rows: &[
                    row("sections.keyboard", "Show", "", Choice(SHOW)),
                    only(
                        |s| s.sections.keyboard != Show::Never,
                        row(
                            "keyboard.format",
                            "Format",
                            "",
                            Choice(&[("language", "EN"), ("layout", "en-US")]),
                        ),
                    ),
                    pin(Item::Keyboard),
                    main_only(Item::Keyboard),
                ],
            },
            Group {
                title: "Tray",
                item: Some(Item::Tray),
                rows: &[
                    row(
                        "sections.tray",
                        "Show",
                        "Stands in for Windows' own tray, which goes on as it was",
                        Choice(SHOW),
                    ),
                    only(
                        |s| s.sections.tray != Show::Never,
                        row(
                            "tray.invertIcons",
                            "Invert the icons",
                            "For black ones on a dark bar, or white ones on a light one",
                            Toggle,
                        ),
                    ),
                    pin(Item::Tray),
                    main_only(Item::Tray),
                ],
            },
            Group {
                title: "AI limits",
                item: Some(Item::Limits),
                rows: &[
                    row(
                        "sections.limits",
                        "Show",
                        "Once a program has said something about them",
                        Choice(SHOW),
                    ),
                    row(
                        "limits.count",
                        "Numbers are what's",
                        "",
                        Choice(&[("left", "Left"), ("used", "Used")]),
                    ),
                    row(
                        "limits.low",
                        "Stands out with this left",
                        "",
                        points(0.0, 100.0, 5.0),
                    ),
                    row(
                        "",
                        "Claude Code",
                        "Through its status line, which still shows what it did",
                        Button(Action::ClaudeCode, "Disconnect"),
                    ),
                    row(
                        "limits.claudeApp",
                        "Claude app",
                        "From the history of limits it keeps on this PC",
                        Toggle,
                    ),
                    row(
                        "limits.codex",
                        "Codex",
                        "From its logs on this PC, and nothing else in them",
                        Toggle,
                    ),
                    row("limits.file", "Own file", "", Text("C:\\limits.json")),
                    row("limits.address", "Own address", "", Text("https://")),
                    pin(Item::Limits),
                    main_only(Item::Limits),
                ],
            },
            Group {
                title: "Power",
                item: Some(Item::Power),
                rows: &[
                    row(
                        "sections.power",
                        "Show",
                        "Not while clicks go through",
                        Choice(SHOW),
                    ),
                    row(
                        "power.delay",
                        "Wait before a restart or shutdown",
                        "Can be cancelled until then",
                        Number {
                            min: 0.0,
                            max: 300.0,
                            step: 5.0,
                            unit: Unit::Seconds,
                        },
                    ),
                    pin(Item::Power),
                    main_only(Item::Power),
                ],
            },
            Group {
                title: "Settings button",
                item: Some(Item::Gear),
                rows: &[
                    row(
                        "sections.gear",
                        "Show",
                        "Right-clicking the bar opens the settings too",
                        Choice(SHOW),
                    ),
                    pin(Item::Gear),
                ],
            },
        ],
    },
    Page {
        id: "layout",
        label: "Layout",
        groups: &[
            Group {
                title: "Bar",
                item: None,
                rows: &[
                    row(
                        "bar.direction",
                        "Edge of the screen",
                        "",
                        Choice(&[("top", "Top"), ("bottom", "Bottom")]),
                    ),
                    row("bar.monitor", "Monitors", "Which ones have a bar", Monitors),
                    row("bar.height", "Height", "", pixels(24.0, 80.0)),
                    row(
                        "bar.attached",
                        "Attached to the edge",
                        "The groups hang from it and curve out into it",
                        Toggle,
                    ),
                    only(
                        |s| !s.bar.attached,
                        row(
                            "bar.margin",
                            "Distance from the edge",
                            "",
                            pixels(0.0, 60.0),
                        ),
                    ),
                    row(
                        "bar.groupGap",
                        "Space between sections",
                        "",
                        pixels(0.0, 60.0),
                    ),
                    only(
                        |s| s.reaches_sides(),
                        row(
                            "bar.attachSides",
                            "Straight at the sides",
                            "No rounded corners at the left and right end of the bar",
                            Toggle,
                        ),
                    ),
                    only(
                        |s| has_margin(s, Side::Left),
                        row(
                            "bar.outerMarginLeft",
                            "Space on the left",
                            "",
                            pixels(0.0, 200.0),
                        ),
                    ),
                    only(
                        |s| has_margin(s, Side::Right),
                        row(
                            "bar.outerMarginRight",
                            "Space on the right",
                            "",
                            pixels(0.0, 200.0),
                        ),
                    ),
                    only(
                        |s| centers(s) && s.bar.outer_margin_left != s.bar.outer_margin_right,
                        row(
                            "bar.keepMiddleCentered",
                            "Center on the screen",
                            "Off, the center is the middle between those spaces",
                            Toggle,
                        ),
                    ),
                    row(
                        "bar.reserveSpace",
                        "Reserve space for Quartz",
                        "Other windows end where the bar begins, in every program",
                        Toggle,
                    ),
                ],
            },
            Group {
                title: "Background",
                item: None,
                rows: &[
                    row(
                        "bar.gradient",
                        "Behind the groups",
                        "It takes clicks, where the space between groups lets them through",
                        Choice(&[
                            ("disabled", "None"),
                            ("top", "From the top"),
                            ("bottom", "From below"),
                            ("solid", "Solid"),
                        ]),
                    ),
                    only(
                        |s| s.bar.gradient != Gradient::Disabled,
                        row(
                            "bar.backgroundSpan",
                            "Reaches",
                            "",
                            Choice(&[
                                ("groups", "Between the margins"),
                                ("widget", "Side to side"),
                            ]),
                        ),
                    ),
                ],
            },
            Group {
                title: "Pointer",
                item: None,
                rows: &[
                    row(
                        "bar.clickThrough",
                        "Click-through",
                        "Every click goes to what's behind the bar",
                        Toggle,
                    ),
                    row(
                        "bar.hoverFade",
                        "Fade under the pointer",
                        "To see what's behind it",
                        Choice(&[
                            ("off", "Never"),
                            ("clickthrough", "In click-through"),
                            ("always", "Always"),
                        ]),
                    ),
                    only(
                        |s| s.bar.hover_fade != HoverFade::Off,
                        row("bar.hoverOpacity", "Faded to", "", points(0.0, 100.0, 5.0)),
                    ),
                    row(
                        "bar.holdFocus",
                        "Keep clicks from borderless games",
                        "The game loses the focus while the pointer is on the bar",
                        Toggle,
                    ),
                ],
            },
        ],
    },
    Page {
        id: "tiling",
        label: "Tiling",
        groups: &[
            Group {
                title: "Auto tiling",
                item: None,
                rows: &[
                    row(
                        "autoTiling",
                        "Keep windows in a layout",
                        "Through GlazeWM. Turn it off in neosoft first",
                        Toggle,
                    ),
                    only(
                        |s| s.auto_tiling,
                        row(
                            "liveWindowSizes",
                            "Notice every resize",
                            "Right away, if your GlazeWM is new enough",
                            Toggle,
                        ),
                    ),
                ],
            },
            Group {
                title: "Where",
                item: None,
                rows: &[
                    row("", "Where", "", Control::Places),
                    row(
                        "",
                        "Its own settings",
                        "If not, it goes by those of its monitor, or of everywhere",
                        Control::Own,
                    ),
                ],
            },
            Group {
                title: "Layout",
                item: None,
                rows: &[row("tiling.layout", "Layout", "", Control::Layouts)],
            },
            Group {
                title: "Shape",
                item: None,
                rows: &[
                    only(
                        |s| s.tiling.layout.splits(),
                        row(
                            "tiling.splitByRatio",
                            "Split by shape",
                            "Wide windows side by side and tall ones on top of each other. If not, in turns",
                            Toggle,
                        ),
                    ),
                    only(
                        |s| {
                            let by_ratio = s.tiling.layout.splits() && s.tiling.split_by_ratio;
                            by_ratio || s.tiling.layout == Layout::Smart
                        },
                        row(
                            "tiling.minAspectRatio",
                            "Side by side from",
                            "How wide a window is for its height",
                            Number {
                                min: 0.5,
                                max: 3.0,
                                step: 0.1,
                                unit: Unit::Ratio,
                            },
                        ),
                    ),
                    only(
                        |s| s.tiling.layout == Layout::Master,
                        row(
                            "tiling.master.side",
                            "Master",
                            "",
                            Choice(&[
                                ("auto", "Auto"),
                                ("left", "Left"),
                                ("right", "Right"),
                                ("top", "Top"),
                                ("bottom", "Bottom"),
                            ]),
                        ),
                    ),
                    only(
                        |s| s.tiling.layout.has_master(),
                        row(
                            "tiling.master.size",
                            "Master size",
                            "",
                            points(10.0, 90.0, 5.0),
                        ),
                    ),
                    only(
                        |s| s.tiling.layout.has_master(),
                        row(
                            "tiling.master.count",
                            "Master windows",
                            "",
                            Number {
                                min: 1.0,
                                max: 5.0,
                                step: 1.0,
                                unit: Unit::Count,
                            },
                        ),
                    ),
                ],
            },
            Group {
                title: "Windows",
                item: None,
                rows: &[
                    only(
                        is_fixed,
                        row(
                            "tiling.newWindows",
                            "New windows",
                            "",
                            Choice(&[
                                ("last", "Last"),
                                ("focused", "After the current"),
                                ("first", "First"),
                            ]),
                        ),
                    ),
                    only(
                        is_fixed,
                        row(
                            "tiling.forceLayout",
                            "Always put windows back",
                            "If not, those you move or resize stay until you reset them",
                            Toggle,
                        ),
                    ),
                ],
            },
        ],
    },
    Page {
        id: "keys",
        label: "Keys",
        groups: &[
            Group {
                title: "Bar",
                item: None,
                rows: &[
                    key(Shortcut::ClickThrough),
                    key(Shortcut::ToggleBar),
                    key(Shortcut::MoveBar),
                    key(Shortcut::OpenSettings),
                ],
            },
            Group {
                title: "Sound",
                item: None,
                rows: &[
                    key(Shortcut::Mute),
                    key(Shortcut::VolumeUp),
                    key(Shortcut::VolumeDown),
                ],
            },
            Group {
                title: "Media",
                item: None,
                rows: &[
                    key(Shortcut::PlayPause),
                    key(Shortcut::Next),
                    key(Shortcut::Previous),
                ],
            },
            Group {
                title: "Open",
                item: None,
                rows: &[
                    key(Shortcut::OpenVolume),
                    key(Shortcut::OpenPlayer),
                    key(Shortcut::OpenCalendar),
                    key(Shortcut::OpenNetwork),
                    key(Shortcut::OpenSystem),
                    key(Shortcut::OpenPower),
                    key(Shortcut::OpenLimits),
                    key(Shortcut::OpenTray),
                    key(Shortcut::OpenTiling),
                ],
            },
            Group {
                title: "Tiling",
                item: None,
                rows: &[
                    key(Shortcut::AutoTiling),
                    key(Shortcut::NextLayout),
                    key(Shortcut::PreviousLayout),
                    key(Shortcut::ResetLayout),
                ],
            },
            Group {
                title: "Timers",
                item: None,
                rows: &[key(Shortcut::ToggleTimer), key(Shortcut::ToggleFocus)],
            },
        ],
    },
    Page {
        id: "config",
        label: "Config",
        groups: &[
            Group {
                title: "Mistakes in the file",
                item: None,
                rows: &[row(
                    "mistakes.lines",
                    "Mistakes",
                    "",
                    Control::Lines(Lines::Mistakes),
                )],
            },
            Group {
                title: "Import",
                item: None,
                rows: &[
                    row("import.lines", "Changes", "", Control::Lines(Lines::Import)),
                    row(
                        "import.apply",
                        "Make these changes",
                        "The file as it is now is kept beside it",
                        Button(Action::ImportApply, "Import"),
                    ),
                    row(
                        "import.cancel",
                        "Leave everything as it is",
                        "",
                        Button(Action::ImportCancel, "Cancel"),
                    ),
                ],
            },
            Group {
                title: "Windows",
                item: None,
                rows: &[
                    row(
                        STARTUP,
                        "Start with Windows",
                        "Only for you. Windows' Startup settings can turn it off too",
                        Toggle,
                    ),
                    row(
                        "updates.check",
                        "Look for updates",
                        "Asks GitHub once a day. A sign on the bar says when there's one",
                        Toggle,
                    ),
                    row(
                        "",
                        "Quit Quartz",
                        "The bar goes until you start it again",
                        Button(Action::Quit, "Quit"),
                    ),
                ],
            },
            Group {
                title: "Settings file",
                item: None,
                rows: &[
                    row(
                        "",
                        "Edit the file",
                        "Changes apply when it's saved",
                        Button(Action::OpenFile, "Open folder"),
                    ),
                    row(
                        "",
                        "Undo the last change",
                        "Or press Ctrl+Z",
                        Button(Action::Undo, "Undo"),
                    ),
                    row(
                        "",
                        "Start over",
                        "Every setting goes back to its default. Undo brings them back",
                        Button(Action::Reset, "Reset all"),
                    ),
                    row(
                        "",
                        "Save a copy",
                        "For another computer, or to keep",
                        Button(Action::Export, "Export…"),
                    ),
                    row(
                        "",
                        "Take settings from a file",
                        "Quartz's or neosoft's. You see what changes first",
                        Button(Action::Import, "Import…"),
                    ),
                    row(
                        "bar.warnings",
                        "Warn about mistakes",
                        "A sign on the bar while the file has some",
                        Toggle,
                    ),
                ],
            },
        ],
    },
];

/// On top of every page while there's a newer version.
pub const UPDATE: Group = Group {
    title: "",
    item: None,
    rows: &[
        row("update.lines", "Update", "", Control::Lines(Lines::Update)),
        row(
            "update.apply",
            "Update Quartz",
            "The bar is gone for a moment. Your settings stay",
            Button(Action::Update, "Update"),
        ),
    ],
};

impl Control {
    /// The nearest value it can have.
    pub fn snap(self, value: f64) -> f64 {
        let Number { min, max, step, .. } = self else {
            return value;
        };
        let snapped = (min + ((value - min) / step).round() * step).clamp(min, max);
        // Without the noise of binary fractions in the file.
        (snapped * 1e4).round() / 1e4
    }

    /// Whether it's written on, with a button beside it that empties it.
    pub fn is_field(self) -> bool {
        matches!(self, Key | Text(_))
    }

    pub fn is_switch(self) -> bool {
        matches!(
            self,
            Toggle | Control::Among(_) | Control::Pin(_) | Control::Own
        )
    }

    /// Whether a switch is on with this value.
    pub fn is_on(self, value: &Value) -> bool {
        match (self, value) {
            (Control::Among(item), Value::Array(list)) => list.contains(&json!(item)),
            (Control::Pin(item), value) => *value == json!(item),
            _ => *value == json!(true),
        }
    }

    /// The value with a switch turned on or off.
    pub fn switched(self, value: &Value, on: bool) -> Value {
        match (self, value) {
            (Control::Among(item), Value::Array(list)) => {
                let mut list = list.clone();
                list.retain(|other| *other != json!(item));
                list.extend(on.then(|| json!(item)));
                list.into()
            }
            (Control::Pin(item), _) => json!(on.then_some(item)),
            _ => on.into(),
        }
    }

    /// How far along its slider a value is, from 0 to 1.
    pub fn part(self, value: f64) -> f64 {
        let Number { min, max, .. } = self else {
            return 0.0;
        };
        ((value - min) / (max - min)).clamp(0.0, 1.0)
    }

    pub fn at_part(self, part: f64) -> f64 {
        let Number { min, max, .. } = self else {
            return 0.0;
        };
        self.snap(min + part.clamp(0.0, 1.0) * (max - min))
    }

    pub fn shown_value(self, value: f64) -> String {
        match self {
            Number {
                unit: Unit::Percent,
                ..
            } => format!("{:.0}%", value * 100.0),
            Number {
                unit: Unit::Points, ..
            } => format!("{value:.0}%"),
            Number {
                unit: Unit::KibPerSecond,
                ..
            } => format!("{value:.0} KiB/s"),
            Number {
                unit: Unit::Seconds,
                ..
            } => format!("{value:.0} s"),
            Number {
                unit: Unit::Minutes,
                ..
            } => format!("{value:.0} min"),
            Number {
                unit: Unit::Ratio, ..
            } => format!("{value:.1} : 1"),
            Number {
                unit: Unit::Count, ..
            } => format!("{value:.0}"),
            _ => format!("{} px", (value * 10.0).round() / 10.0),
        }
    }
}

const SHOW: &[(&str, &str)] = &[
    ("auto", "If it fits"),
    ("true", "Always"),
    ("false", "Never"),
];

/// The value a choice stands for in the file, where `true` and `false` aren't text.
pub fn chosen(option: &str) -> Value {
    option.parse::<bool>().map_or(json!(option), |on| json!(on))
}

pub fn item_name(item: Item) -> &'static str {
    match item {
        Item::Workspaces => "Workspaces",
        Item::Clock => "Clock",
        Item::Media => "Media",
        Item::Volume => "Volume",
        Item::Network => "Network",
        Item::Cpu => "CPU",
        Item::Memory => "Memory",
        Item::Disk => "Disk",
        Item::Battery => "Battery",
        Item::Weather => "Weather",
        Item::Keyboard => "Keyboard layout",
        Item::Tray => "Tray",
        Item::Limits => "AI limits",
        Item::Power => "Power",
        Item::Gear => "Settings button",
    }
}

/// The value at a path like `media.barArt`.
pub fn value(settings: &Settings, path: &str) -> Value {
    if let Some(picked) = settings.theme.picked().read(path) {
        return json!(picked);
    }
    // On, it still does nothing with some palettes.
    if path == "theme.adaptive" {
        return json!(settings.adapts());
    }
    // Colours are those of the theme that's picked.
    if path == "theme.colors" {
        return json!(settings.theme.own());
    }
    if let Some(name) = path.strip_prefix("theme.colors.") {
        return json!(settings.theme.own().get(name));
    }
    let all = serde_json::to_value(settings).unwrap_or(json!(null));
    all.pointer(&format!("/{}", path.replace('.', "/")))
        .cloned()
        .unwrap_or(json!(null))
}

/// Whether Quartz starts with Windows, which Windows keeps and not the file.
pub const STARTUP: &str = "startup.on";

/// Whether a row is about the window itself and not a setting.
pub fn virtually(path: &str) -> bool {
    [
        "colors.",
        "colour.",
        "hidden.",
        "import.",
        "mistakes.",
        "palette.",
        "startup.",
        "update.",
    ]
    .iter()
    .any(|start| path.starts_with(start))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::PRESETS;
    use crate::tiling::{MasterSide, NewWindows};

    fn rows() -> impl Iterator<Item = &'static Row> {
        PAGES
            .iter()
            .flat_map(|page| page.groups)
            .flat_map(|group| group.rows)
    }

    fn leaves(value: &Value, path: String, into: &mut Vec<String>) {
        match value {
            Value::Object(map) => {
                for (key, value) in map {
                    leaves(
                        value,
                        if path.is_empty() {
                            key.clone()
                        } else {
                            format!("{path}.{key}")
                        },
                        into,
                    );
                }
            }
            _ => into.push(path),
        }
    }

    #[test]
    fn every_setting_has_one_row() {
        let mut settings = Vec::new();
        leaves(
            &serde_json::to_value(Settings::default()).unwrap(),
            String::new(),
            &mut settings,
        );
        let mut shown: Vec<_> = rows()
            .filter(|row| !row.path.is_empty() && !virtually(row.path))
            .map(|row| row.path.to_owned())
            .collect();
        settings.sort();
        shown.sort();
        // One list can have a switch for each thing that can be in it.
        shown.dedup();
        // The map is about all of these.
        settings.push("arrangement".into());
        // It's empty until a colour is chosen.
        settings.push("theme.colors".into());
        // The palette and its sides are picked in place of these.
        settings.retain(|path| !path.ends_with("reset") && !path.ends_with("Preset"));
        // Icons are pinned and ordered by dragging them, and so are the sections.
        settings.retain(|path| {
            !["tray.pinned", "tray.order"].contains(&path.as_str())
                && !path.starts_with("arrangement.")
        });
        settings.sort();
        assert_eq!(settings, shown);
    }

    #[test]
    fn everything_offered_is_accepted() {
        // What only the window knows isn't in the file.
        for row in rows().filter(|row| !virtually(row.path)) {
            let values: Vec<Value> = match row.control {
                Toggle => vec![json!(true), json!(false)],
                Control::Among(_) | Control::Pin(_) => {
                    let now = value(&Settings::default(), row.path);
                    [true, false]
                        .map(|on| row.control.switched(&now, on))
                        .to_vec()
                }
                Choice(options) => options.iter().map(|(value, _)| chosen(value)).collect(),
                Number { min, max, .. } => {
                    vec![json!(min), json!(max), json!(row.control.at_part(0.37))]
                }
                Themes => PRESETS.iter().map(|theme| json!(theme.name)).collect(),
                Monitors => vec![json!("primary"), json!(r"\\.\DISPLAY2")],
                Drives => vec![json!("C:\\"), json!("D:\\")],
                Map => vec![
                    serde_json::to_value(Settings::default().arrangement.moved(Item::Cpu, 0, 0))
                        .unwrap(),
                ],
                Key => vec![json!(""), json!("Ctrl+Alt+M"), json!("PageUp")],
                Text(_) if row.path == "limits.file" => vec![json!(""), json!("C:\\a b.json")],
                Text(_) if row.path == "clock.calendars" => {
                    vec![json!(""), json!("https://example.com/a.ics; C:\\b c.ics")]
                }
                Text(_) if row.path == "limits.address" => {
                    vec![
                        json!(""),
                        json!("https://example.com/a?b=1"),
                        json!("http://localhost:80"),
                    ]
                }
                Text(_) => vec![json!(""), json!("São Paulo, Brazil"), json!("-23.5, -46.6")],
                Control::Layouts => Layout::real().iter().map(|one| json!(one)).collect(),
                Button(..)
                | Shades(_)
                | Control::Hidden
                | Control::Places
                | Control::Own
                | Control::Colors
                | Control::Field
                | Control::Refs
                | Control::Fonts
                | Control::Lines(_) => continue,
            };
            for offered in values {
                let text = Settings::edit("", row.path, offered.clone())
                    .unwrap_or_else(|error| panic!("{error}"));
                let kept = value(&Settings::read(&text).0, row.path);
                let same = kept == offered
                    || (kept.as_f64().zip(offered.as_f64()))
                        .is_some_and(|(a, b)| (a - b).abs() < 1e-5);
                assert!(same, "{}: {offered} became {kept}", row.path);
            }
        }
    }

    #[test]
    fn a_switch_can_be_about_one_thing_in_a_list() {
        let (cpu, list) = (Control::Among(Item::Cpu), json!(["media", "volume"]));
        assert!(!cpu.is_on(&list) && Control::Among(Item::Media).is_on(&list));
        let with = cpu.switched(&list, true);
        assert_eq!(with, json!(["media", "volume", "cpu"]));
        assert!(cpu.is_on(&with) && cpu.switched(&with, true) == with);
        assert_eq!(cpu.switched(&with, false), list);
        assert_eq!(Toggle.switched(&json!(true), false), json!(false));
    }

    #[test]
    fn only_what_can_be_in_the_center_can_be_pinned() {
        let clock = Control::Pin(Item::Clock);
        assert_eq!(clock.switched(&json!(null), true), json!("clock"));
        assert!(clock.is_on(&json!("clock")) && !clock.is_on(&json!("media")));
        assert_eq!(clock.switched(&json!("clock"), false), json!(null));
        let offered = |text: &str| -> Vec<_> {
            let settings = Settings::read(text).0;
            let shown = rows().filter(|row| row.is_shown(&settings));
            shown
                .filter_map(|row| match row.control {
                    Control::Pin(item) => Some(item),
                    _ => None,
                })
                .collect()
        };
        let all = Item::ALL.iter().filter(|item| !unfinished(**item));
        assert_eq!(offered("{}").len(), all.count());
        let some = r#"{"arrangement":{"left":[["workspaces","clock"]],"middle":[["media"],["volume"]],"right":[["network"]]}}"#;
        assert_eq!(offered(some), [Item::Media, Item::Volume]);
        assert_eq!(
            offered(r#"{"arrangement":{"left":[["cpu"]],"middle":null}}"#),
            []
        );
    }

    #[test]
    fn what_is_joined_is_pinned_by_either_switch() {
        let on = |joined: bool, pinned: &str| {
            let text = format!(
                r#"{{"bar":{{"pinToCenter":"{pinned}"}},"media":{{"joinClock":{joined}}},"arrangement":{{"left":null,"middle":[["clock","media"],["volume"]],"right":null}}}}"#
            );
            let settings = Settings::read(&text).0;
            [Item::Clock, Item::Media, Item::Volume].map(|item| {
                let row = pin(item);
                let value = row.seen_as(value(&settings, row.path), &settings);
                row.control.is_on(&value)
            })
        };
        assert_eq!(on(true, "clock"), [true, true, false]);
        assert_eq!(on(true, "media"), [true, true, false]);
        assert_eq!(on(true, "volume"), [false, false, true]);
        assert_eq!(on(false, "media"), [false, true, false]);
    }

    #[test]
    fn nothing_is_offered_for_what_is_not_finished() {
        let settings = Settings::read(r#"{"sections":{"tray":true}}"#).0;
        let trays = rows().filter(|row| {
            let item = matches!(
                row.control,
                Control::Pin(Item::Tray) | Control::Among(Item::Tray)
            );
            item || row.path.starts_with("tray.")
                || ["sections.tray", "keys.openTray"].contains(&row.path)
        });
        let shown: Vec<_> = trays.map(|row| row.is_shown(&settings)).collect();
        assert_eq!(shown, [crate::hidden::TRAY_READY; 5]);
    }

    #[test]
    fn settings_of_the_sides_show_while_they_do_something() {
        let shown = |bar: Value, arrangement: Value| -> Vec<usize> {
            let text = json!({"bar": bar, "arrangement": arrangement}).to_string();
            let (settings, ignored) = Settings::read(&text);
            assert!(ignored.is_empty(), "{ignored:?}");
            let paths = [
                "bar.attachSides",
                "bar.outerMarginLeft",
                "bar.outerMarginRight",
                "bar.keepMiddleCentered",
                "bar.backgroundSpan",
            ];
            let all = rows().filter(|row| row.is_shown(&settings));
            let all = all.filter_map(|row| paths.iter().position(|path| *path == row.path));
            all.collect()
        };
        let center = json!({});
        let left = json!({"left": [["workspaces"]], "right": null});
        let each =
            json!({"left": [["workspaces"]], "middle": [["clock"], ["media"]], "right": [["cpu"]]});
        let edges = json!({"left": [["workspaces"]], "middle": null, "right": [["cpu"]]});
        assert!(shown(json!({}), center.clone()).is_empty());
        // An empty group has nothing at the side either.
        assert!(shown(json!({}), json!({"left": [[]]})).is_empty());
        assert_eq!(shown(json!({}), left.clone()), [0, 1]);
        assert_eq!(shown(json!({}), each.clone()), [0, 1, 2]);
        let uneven = json!({"outerMarginLeft": 40});
        assert_eq!(shown(uneven.clone(), each), [0, 1, 2, 3]);
        assert_eq!(shown(uneven.clone(), edges), [0, 1, 2]);
        assert!(shown(uneven.clone(), center.clone()).is_empty());
        assert_eq!(shown(uneven, left.clone()), [0, 1, 3]);
        let between = json!({"outerMarginLeft": 40, "keepMiddleCentered": false});
        assert_eq!(shown(between, left), [0, 1, 2, 3]);
        assert_eq!(shown(json!({"gradient": "solid"}), center), [1, 2, 4]);
    }

    #[test]
    fn every_shortcut_has_a_row() {
        let mut keys: Vec<_> = rows()
            .filter(|row| row.control == Key)
            .map(|row| (row.path, row.label))
            .collect();
        let mut all = Shortcut::ALL.map(|s| (s.path(), s.name()));
        keys.sort_unstable();
        all.sort_unstable();
        assert_eq!(keys, all);
    }

    #[test]
    fn choices_offer_everything_there_is() {
        let count = |path| {
            rows().find(|row| row.path == path).map(|row| {
                if let Choice(options) = row.control {
                    options.len()
                } else {
                    0
                }
            })
        };
        use crate::settings::{Animations, Dot, Edge, MediaStyle};
        assert_eq!(count("skin"), Some(Skin::ALL.len()));
        assert_eq!(
            count("glass.backdrop"),
            Some(crate::settings::Backdrop::ALL.len())
        );
        assert_eq!(count("media.barArt"), Some(BarArt::ALL.len()));
        assert_eq!(count("bar.direction"), Some(Edge::ALL.len()));
        assert_eq!(count("workspaces.style"), Some(WorkspaceStyle::ALL.len()));
        assert_eq!(count("media.style"), Some(MediaStyle::ALL.len()));
        assert_eq!(count("clock.dot"), Some(Dot::ALL.len()));
        assert_eq!(count("bar.hoverFade"), Some(HoverFade::ALL.len()));
        use crate::settings::BackgroundSpan;
        assert_eq!(count("bar.gradient"), Some(Gradient::ALL.len()));
        assert_eq!(count("bar.backgroundSpan"), Some(BackgroundSpan::ALL.len()));
        use crate::settings::{AlbumArt, NetworkUnits};
        assert_eq!(count("media.albumArt"), Some(AlbumArt::ALL.len()));
        use crate::settings::LimitCount;
        assert_eq!(count("limits.count"), Some(LimitCount::ALL.len()));
        assert_eq!(count("network.units"), Some(NetworkUnits::ALL.len()));
        use crate::settings::{KeyboardFormat, TemperatureUnit};
        assert_eq!(count("weather.unit"), Some(TemperatureUnit::ALL.len()));
        assert_eq!(count("keyboard.format"), Some(KeyboardFormat::ALL.len()));
        assert_eq!(count("tiling.master.side"), Some(MasterSide::ALL.len()));
        assert_eq!(count("tiling.newWindows"), Some(NewWindows::ALL.len()));
        assert_eq!(count("performance.animations"), Some(Animations::ALL.len()));
    }

    #[test]
    fn numbers_snap_to_clean_steps() {
        let tint = Number {
            min: 0.0,
            max: 1.0,
            step: 0.05,
            unit: Unit::Percent,
        };
        assert_eq!(tint.snap(0.5500000119), 0.55);
        assert_eq!((tint.at_part(-1.0), tint.at_part(2.0)), (0.0, 1.0));
        assert_eq!(tint.shown_value(0.55), "55%");
        assert_eq!(pixels(8.0, 32.0).snap(14.4), 14.0);
        assert_eq!(pixels(8.0, 32.0).shown_value(14.5), "14.5 px");
    }
}
