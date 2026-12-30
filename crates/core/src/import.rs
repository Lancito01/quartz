//! Settings from a file: Quartz's own, or neosoft's of any version. Nothing is changed here; it says what would be.

use crate::{
    colors,
    form::{self, Control, Row, pages},
    presets,
    settings::{Item, Settings},
    widget,
};
use serde_json::{Map, Value, json};

/// Far more than any settings file, and little enough to read at once.
pub const LARGEST: usize = 1 << 20;

/// The newest neosoft format there's a mapping for.
const NEWEST: u64 = 3;

/// What importing a file would do.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// The settings file as it would be.
    pub text: String,
    /// Like `neosoft (version 3)`.
    pub from: String,
    /// What would be different, one line for each.
    pub changes: Vec<String>,
    /// Those of them that take over a part of Windows, or send something out.
    pub takes_over: Vec<String>,
    /// What's in the file and has no counterpart, or doesn't fit.
    pub left_out: Vec<String>,
}

/// The text of a file, in UTF-8 with or without a mark, or in UTF-16 with one.
pub fn decode(bytes: &[u8]) -> Result<String, String> {
    let wrong = || "it isn't text in UTF-8 or UTF-16".to_owned();
    let wide = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        let pairs = rest.chunks(2);
        let units: Option<Vec<u16>> = pairs.map(|two| Some(unit(two.try_into().ok()?))).collect();
        String::from_utf16(&units.ok_or_else(wrong)?).map_err(|_| wrong())
    };
    match bytes {
        [0xff, 0xfe, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => wide(rest, u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] | rest => {
            String::from_utf8(rest.to_vec()).map_err(|_| wrong())
        }
    }
}

/// The settings as a file to keep or to take elsewhere.
pub fn export(text: &str) -> String {
    let mut document = match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
        Ok(Value::Object(document)) => document,
        // With mistakes in the file, what counts of it.
        _ => match serde_json::to_value(Settings::read(text).0) {
            Ok(Value::Object(all)) => all,
            _ => Map::new(),
        },
    };
    document.insert("$window".into(), 1.into());
    let text = serde_json::to_string_pretty(&document).expect("it's plain data");
    text + "\n"
}

/// What importing these bytes over the settings in `current` would do. `installed` says whether there's a font of a name.
pub fn plan(bytes: &[u8], current: &str, installed: &dyn Fn(&str) -> bool) -> Result<Plan, String> {
    if bytes.len() > LARGEST {
        return Err("the file is too large for settings".into());
    }
    let text = decode(bytes)?;
    let given = match serde_json::from_str(&relaxed(&text)) {
        Ok(Value::Object(given)) => given,
        Ok(_) => return Err("the file has to hold an object".into()),
        Err(error) => return Err(format!("the file isn't JSON: {error}")),
    };
    let mut plan = if given.contains_key("$window") || !is_neosofts(&given) {
        windows_own(given)?
    } else {
        neosofts(given, current, installed)?
    };
    compare(current, &mut plan);
    Ok(plan)
}

/// Without the comments and the commas at the ends of lists, which neosoft allows.
fn relaxed(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut letters = text.chars().peekable();
    let (mut quoted, mut comma) = (false, None);
    while let Some(letter) = letters.next() {
        if quoted {
            out.push(letter);
            if letter == '\\' {
                out.extend(letters.next());
            } else if letter == '"' {
                quoted = false;
            }
            continue;
        }
        match (letter, letters.peek()) {
            ('/', Some('/')) => while letters.next_if(|next| *next != '\n').is_some() {},
            ('/', Some('*')) => {
                letters.next();
                let mut star = false;
                for next in letters.by_ref() {
                    if star && next == '/' {
                        break;
                    }
                    star = next == '*';
                }
                out.push(' ');
            }
            _ => {
                if matches!(letter, '}' | ']')
                    && let Some(at) = comma
                {
                    out.replace_range(at..at + 1, " ");
                }
                if !letter.is_whitespace() {
                    comma = (letter == ',').then_some(out.len());
                }
                quoted = letter == '"';
                out.push(letter);
            }
        }
    }
    out
}

/// Quartz's file replaces what's there.
fn windows_own(mut given: Map<String, Value>) -> Result<Plan, String> {
    given.remove("$window");
    let count = given.len();
    let mut document = Value::Object(given);
    let (_, ignored) = Settings::read(&document.to_string());
    let mut left_out = Vec::new();
    for problem in ignored {
        if let Some((path, _)) = problem.split_once(": ") {
            remove(&mut document, path);
        }
        left_out.push(problem);
    }
    let left = document.as_object().map_or(0, Map::len);
    if left == 0 && count > 0 {
        return Err("nothing in the file is a setting".into());
    }
    let text = serde_json::to_string_pretty(&document).expect("it was JSON before") + "\n";
    Ok(Plan {
        text,
        from: "Quartz".into(),
        left_out,
        ..Plan::default()
    })
}

/// Takes out what's at a path like `bar.height`. Names with dots in them are found too.
fn remove(document: &mut Value, path: &str) {
    let Value::Object(map) = document else { return };
    if map.remove(path).is_some() {
        return;
    }
    let inner = map.keys().find_map(|key| {
        let rest = path.strip_prefix(key.as_str())?.strip_prefix('.')?;
        Some((key.clone(), rest.to_owned()))
    });
    if let Some((key, rest)) = inner {
        remove(&mut map[&key], &rest);
        if map[&key].as_object().is_some_and(Map::is_empty) {
            map.remove(&key);
        }
    }
}

const V1_MOVES: [(&str, &str); 7] = [
    ("direction", "bar.direction"),
    ("gradient", "bar.gradient"),
    ("attachSides", "bar.attachSides"),
    ("backgroundEffect", "bar.backgroundEffect"),
    ("transitionDuration", "bar.transitionDuration"),
    ("use24hClock", "clock.use24h"),
    ("showSeconds", "clock.showSeconds"),
];

/// On by default in 1.x, where every file repeated it, so only anything else was chosen.
const V1_ON: [(&str, &str); 8] = [
    ("enableAutoTiling", "autoTiling"),
    ("showShutdownButton", "sections.power"),
    ("showHeartButton", "sections.heart"),
    ("showCpuSection", "sections.cpu"),
    ("showMemorySection", "sections.memory"),
    ("showBatterySection", "sections.battery"),
    ("showNetworkSection", "sections.network"),
    ("showWeatherSection", "sections.weather"),
];

/// And those that were off.
const V1_OFF: [(&str, &str); 2] = [
    ("useThinnerWorkspaceButtons", "workspaces.thinButtons"),
    ("showFullDateByDefault", "clock.fullDate"),
];

/// Keys only neosoft has, by which its files are known when they don't say their version.
const NEOSOFTS: [&str; 15] = [
    "sections.clock",
    "sections.settings",
    "sections.heart",
    "sections.tray",
    "theme.customCss",
    "taskbarIntegration",
    "providers",
    "tray",
    "clickThroughByDefault",
    "clickThroughHidesButtons",
    "bar.backgroundEffect",
    "bar.transitionDuration",
    "bar.fitWindowToGroups",
    "network.graph",
    "volume.micIndicator",
];

fn at<'a>(document: &'a Map<String, Value>, path: &str) -> Option<&'a Value> {
    let mut keys = path.split('.');
    let first = document.get(keys.next()?)?;
    keys.try_fold(first, |place, key| place.get(key))
}

fn is_neosofts(given: &Map<String, Value>) -> bool {
    let v1 = V1_MOVES.iter().chain(&V1_ON).chain(&V1_OFF);
    given.get("version").is_some_and(Value::is_number)
        || v1.map(|(old, _)| *old).any(|key| given.contains_key(key))
        || [
            "useCelsiusByDefault",
            "providersConfig",
            "extendVolumeSliderByDefault",
        ]
        .iter()
        .any(|key| given.contains_key(*key))
        || NEOSOFTS.iter().any(|path| at(given, path).is_some())
        || at(given, "bar.direction").is_some_and(|value| value == "floating")
        || at(given, "bar.groupGap").is_some_and(Value::is_string)
}

/// Every value at its path. Objects with names of the owner's own stay whole.
fn leaves(value: &Value, path: String, into: &mut Vec<(String, Value)>) {
    let whole = ["theme.colors", "tiling.workspaces", "tiling.monitors"].contains(&path.as_str());
    match value {
        Value::Object(map) if !whole => {
            for (key, value) in map {
                let path = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                leaves(value, path, into);
            }
        }
        _ => into.push((path, value.clone())),
    }
}

/// Upgrades an old neosoft document, as neosoft does itself.
fn upgraded(mut given: Map<String, Value>, version: u64) -> Vec<(String, Value)> {
    let mut all = Vec::new();
    if version < 2 {
        for (old, path) in V1_MOVES {
            if let Some(value) = given.remove(old) {
                all.push((path.to_owned(), value));
            }
        }
        for (table, usual) in [(&V1_ON[..], true), (&V1_OFF[..], false)] {
            for (old, path) in table {
                if let Some(value) = given.remove(*old).filter(|value| *value != usual) {
                    all.push(((*path).to_owned(), value));
                }
            }
        }
        given.remove("extendVolumeSliderByDefault");
        if given.remove("useCelsiusByDefault") == Some(false.into()) {
            all.push(("weather.unit".into(), "fahrenheit".into()));
        }
        if let Some(providers) = given.remove("providersConfig") {
            for (old, path) in [
                ("refreshIntervals", "providers.refreshIntervals"),
                ("enableErrorLogging", "providers.logErrors"),
            ] {
                if let Some(value) = providers.get(old) {
                    all.push((path.into(), value.clone()));
                }
            }
        }
    }
    given.remove("version");
    given.remove("$schema");
    leaves(&Value::Object(given), String::new(), &mut all);
    if version < 3
        && all
            .iter()
            .any(|(path, value)| path == "media.style" && value == "equalizer")
    {
        all.retain(|(path, _)| path != "media.style" && path != "media.equalizer");
        all.push(("media.style".into(), "modern".into()));
        all.push(("media.equalizer".into(), true.into()));
    }
    all
}

/// Those with the same name and values in both.
const SAME: [&str; 69] = [
    "bar.gradient",
    "bar.attachSides",
    "bar.keepMiddleCentered",
    "bar.hoverFade",
    "bar.hoverOpacity",
    "theme.preset",
    "theme.adaptive",
    "theme.lightBackdropPreset",
    "theme.darkBackdropPreset",
    "theme.adaptiveThreshold",
    "sections.cpu",
    "sections.memory",
    "sections.disk",
    "sections.battery",
    "sections.media",
    "sections.keyboard",
    "sections.volume",
    "sections.weather",
    "sections.power",
    "sections.tray",
    "tray.pinned",
    "tray.order",
    "tray.invertIcons",
    "workspaces.style",
    "workspaces.thinButtons",
    "workspaces.scrollToSwitch",
    "workspaces.dimEmpty",
    "workspaces.showIcons",
    "workspaces.clickToFocus",
    "workspaces.showPaused",
    "workspaces.showLayout",
    "power.delay",
    "cpu.highUsage",
    "memory.highUsage",
    "disk.mountPoint",
    "disk.highUsage",
    "battery.midCharge",
    "battery.lowCharge",
    "network.units",
    "network.dimBelow",
    "volume.scrollStep",
    "keyboard.format",
    "media.style",
    "media.equalizer",
    "media.appIcon",
    "media.scrollSessions",
    "media.albumArt",
    "media.barArt",
    "media.barArtSpin",
    "media.barArtSpinAll",
    "media.liveEqualizer",
    "weather.unit",
    "clock.use24h",
    "clock.showSeconds",
    "clock.fullDate",
    "clock.dot",
    "autoTiling",
    "tiling.layout",
    "tiling.splitByRatio",
    "tiling.minAspectRatio",
    "tiling.master.side",
    "tiling.master.size",
    "tiling.master.count",
    "tiling.newWindows",
    "tiling.forceLayout",
    "tiling.workspaces",
    "tiling.monitors",
    "liveWindowSizes",
    "performance.animations",
];

/// Why neosoft's setting has nothing here, or None for one that goes without saying.
fn nothing(path: &str, value: &Value) -> Option<String> {
    let off = *value == false || value.is_null() || value == "" || *value == json!({});
    let why = match path {
        "theme.customCss" if off => return None,
        "theme.customCss" => "custom CSS can't be used, as there's no web page",
        "sections.settings" => "there's no settings button; a right click on the bar has them",
        "sections.heart" => "there's no heart button",
        "sections.clock" if *value == true => return None,
        "sections.clock" => "the clock can't be hidden",
        "bar.fitWindowToGroups" => "clicks always pass between the groups",
        "bar.transitionDuration" => "movements have their own times",
        "network.graph" => "the graph is in the network's flyout, not on the bar",
        "media.titleOpensFlyout" if *value == true => return None,
        "media.titleOpensFlyout" => "a click always opens the player, and the middle button pauses",
        "volume.micIndicator" if off => return None,
        "volume.micIndicator" => "there's no microphone mark yet",
        "performance.keepFlyoutsReady" => "flyouts open at once as they are",
        "clickThroughHidesButtons" => "the power button always hides while clicks go through",
        "taskbarIntegration.enabled" if off => return None,
        _ if path.starts_with("taskbarIntegration.") => "there's no taskbar integration yet",
        _ if path.starts_with("providers.") => "nothing is read on an interval of your own",
        _ => "not a setting of Quartz",
    };
    Some(format!("{path}: {why}"))
}

/// A CSS length in pixels, where `rem` is the size of the text.
fn pixels(value: &Value, rem: f64) -> Option<f64> {
    if let Some(number) = value.as_f64() {
        return Some(number);
    }
    let text = value.as_str()?.trim();
    let (number, unit) = text.split_at(
        text.find(|c: char| c.is_ascii_alphabetic())
            .unwrap_or(text.len()),
    );
    let number: f64 = number.trim().parse().ok().filter(|n: &f64| n.is_finite())?;
    match unit {
        "px" => Some(number),
        "rem" | "em" => Some(number * rem),
        "" if number == 0.0 => Some(0.0),
        _ => None,
    }
}

fn neosofts(
    given: Map<String, Value>,
    current: &str,
    installed: &dyn Fn(&str) -> bool,
) -> Result<Plan, String> {
    let version = given.get("version").and_then(Value::as_u64).unwrap_or(1);
    let mut plan = Plan {
        from: format!("neosoft (version {version})"),
        ..Plan::default()
    };
    if version > NEWEST {
        plan.left_out.push(format!(
            "the file is of a newer neosoft (version {version}): only what's known is taken"
        ));
    }
    let all = upgraded(given, version);
    let value = |path: &str| all.iter().find(|(other, _)| other == path).map(|(_, v)| v);
    let rem = value("theme.fontSize")
        .and_then(|size| pixels(size, 16.0))
        .unwrap_or(14.0);
    let mut text = match current.trim_start_matches('\u{feff}') {
        // A broken file can't be added to, so this starts over.
        current if serde_json::from_str::<Map<String, Value>>(current).is_ok() => {
            current.to_owned()
        }
        _ => "{}".into(),
    };
    let mut known = 0;
    let mut set = |plan: &mut Plan, from: &str, path: &str, value: Value| match Settings::edit(
        &text, path, value,
    ) {
        Ok(new) => {
            text = new;
            known += 1;
        }
        Err(error) => {
            let why = error
                .split_once(": ")
                .map_or(error.as_str(), |(_, why)| why);
            plan.left_out.push(format!("{from}: {why}"));
        }
    };

    let mut arrangement = [None, None, None];
    let mut own = Vec::new();
    let (mut placement, mut position) = (None, None);
    // It has any two themes for something dark and light behind it, and doesn't use the one for always then.
    let pair = value("theme.adaptive") == Some(&json!(true))
        && value("theme.darkBackdropPreset").is_some_and(Value::is_string);
    for (path, value) in &all {
        let path = path.as_str();
        if pair && path == "theme.preset" {
            continue;
        }
        // Its wave is the one that flows.
        if path == "media.progressWave" {
            let kind = match value {
                Value::Bool(true) => "wave".into(),
                Value::Bool(false) => "line".into(),
                other => other.clone(),
            };
            set(&mut plan, path, "media.progress", kind);
            continue;
        }
        if SAME.contains(&path) {
            let value = value.clone();
            if ["tiling.workspaces", "tiling.monitors"].contains(&path)
                && let Value::Object(entries) = &value
            {
                // One at a time, so that a wrong one doesn't take the others along.
                let mut fine = Map::new();
                for (name, entry) in entries {
                    let one = json!({ (name.as_str()): entry });
                    match Settings::edit("{}", path, one) {
                        Ok(_) => _ = fine.insert(name.clone(), entry.clone()),
                        Err(error) => plan.left_out.push(error),
                    }
                }
                set(&mut plan, path, path, Value::Object(fine));
            } else {
                set(&mut plan, path, path, value);
            }
            continue;
        }
        let length = |least: f64, most: f64| {
            let pixels = pixels(value, rem).map(|n| n.round().clamp(least, most));
            pixels.map(Value::from)
        };
        let not_a_length = format!("{path}: it isn't a length in pixels or rem");
        match path {
            "bar.direction" => match value.as_str() {
                Some("floating") => set(&mut plan, path, "bar.attached", false.into()),
                Some(edge @ ("top" | "bottom")) => {
                    set(&mut plan, path, "bar.direction", edge.into());
                    set(&mut plan, path, "bar.attached", true.into());
                }
                _ => plan
                    .left_out
                    .push(format!("{path}: it isn't top, bottom or floating")),
            },
            "bar.outerMarginLeft" | "bar.outerMarginRight" | "bar.groupGap" => {
                let most = if path == "bar.groupGap" {
                    500.0
                } else {
                    2000.0
                };
                match length(0.0, most) {
                    Some(pixels) => set(&mut plan, path, path, pixels),
                    None if value.is_null() => {}
                    None => plan.left_out.push(not_a_length),
                }
            }
            "theme.fontSize" => match pixels(value, 16.0) {
                Some(size) => set(&mut plan, path, path, json!(size)),
                None => plan.left_out.push(not_a_length),
            },
            "theme.radius" => match length(0.0, 50.0) {
                Some(radius) => set(&mut plan, path, path, radius),
                None => plan.left_out.push(not_a_length),
            },
            "theme.colors" => {
                let empty = Map::new();
                let given = value.as_object().unwrap_or(&empty);
                // Ours say which theme each is of.
                if !given.is_empty() && given.values().all(Value::is_object) {
                    set(&mut plan, path, path, value.clone());
                    continue;
                }
                for (name, colour) in given {
                    let from = format!("theme.colors.{name}");
                    match colors::named(name) {
                        // Once the theme they're for is picked.
                        Some(one) => own.push((from, one.path, colour.clone())),
                        None => plan
                            .left_out
                            .push(format!("{from}: there's no such colour here")),
                    }
                }
            }
            "theme.fontFamily" => {
                let Some(list) = value.as_str() else { continue };
                let names = list
                    .split(',')
                    .map(|name| name.trim().trim_matches(['"', '\'']));
                let found = names.clone().find_map(|name| {
                    if ["figtree", "figtree variable"].contains(&name.to_lowercase().as_str()) {
                        Some("")
                    } else {
                        installed(name).then_some(name)
                    }
                });
                match found {
                    Some(name) => set(&mut plan, path, path, name.into()),
                    None => plan
                        .left_out
                        .push(format!("{path}: none of {list} is installed")),
                }
            }
            "bar.backgroundEffect" => match value.as_str() {
                Some("inherit") => {}
                Some(effect @ ("acrylic" | "blur" | "mica")) => {
                    let backdrop = if effect == "mica" {
                        "wallpaper"
                    } else {
                        "live"
                    };
                    set(&mut plan, path, "skin", "glass".into());
                    set(&mut plan, path, "glass.backdrop", backdrop.into());
                }
                _ => plan
                    .left_out
                    .push(format!("{path}: there's no such effect here")),
            },
            "bar.primaryMonitorOnly" => {
                let items = value.as_array().into_iter().flatten();
                let mut ours: Vec<&str> =
                    items.filter_map(Value::as_str).filter_map(item).collect();
                ours.dedup();
                set(&mut plan, path, path, json!(ours));
            }
            "bar.pinToCenter" => match value.as_str() {
                Some(name) => match item(name) {
                    Some(name) => set(&mut plan, path, path, name.into()),
                    None => plan
                        .left_out
                        .push(format!("{path}: {name} isn't on Quartz's bar")),
                },
                None => set(&mut plan, path, path, Value::Null),
            },
            "bar.groupPlacement" => placement = value.as_str(),
            "bar.islandsPosition" => position = value.as_str(),
            "arrangement.left" => arrangement[0] = value.as_array(),
            "arrangement.middle" => arrangement[1] = value.as_array(),
            "arrangement.right" => arrangement[2] = value.as_array(),
            "sections.network" => {
                let ours = match value.as_str() {
                    Some(part @ ("interface" | "statistics")) => {
                        plan.left_out.push(format!(
                            "{path}: \"{part}\" alone can't be had; the whole section shows if there's room"
                        ));
                        "auto".into()
                    }
                    _ => value.clone(),
                };
                set(&mut plan, path, path, ours);
            }
            "clickThroughByDefault" => set(&mut plan, path, "bar.clickThrough", value.clone()),
            _ => plan.left_out.extend(nothing(path, value)),
        }
    }

    for (from, path, colour) in own {
        set(&mut plan, &from, path, colour);
    }

    if arrangement.iter().any(Option::is_some) || placement.is_some() || position.is_some() {
        let islands = placement == Some("islands");
        let at = match position {
            Some("left") => 0,
            Some("right") => 2,
            _ => 1,
        };
        let groups = arranged(arrangement);
        let sides = if islands {
            let mut sides = [Value::Null, Value::Null, Value::Null];
            sides[at] = json!(groups);
            sides
        } else {
            groups.map(|group| json!([group]))
        };
        let [left, middle, right] = sides;
        let whole = json!({"left": left, "middle": middle, "right": right});
        set(&mut plan, "arrangement", "arrangement", whole);
    }

    if known == 0 {
        return Err("nothing in the file is a setting Quartz has".into());
    }
    plan.text = text;
    Ok(plan)
}

/// What one of neosoft's sections is called here.
fn item(name: &str) -> Option<&'static str> {
    Some(match name {
        "buttons" | "power" => "power",
        "cpu" => "cpu",
        "memory" => "memory",
        "disk" => "disk",
        "battery" => "battery",
        "network" => "network",
        "media" => "media",
        "keyboard" => "keyboard",
        "volume" => "volume",
        "weather" => "weather",
        "clock" => "clock",
        "tray" => "tray",
        "workspaces" => "workspaces",
        _ => return None,
    })
}

/// neosoft's three groups as sections of ours. Each once, those that are missing at the end of the group they start in,
/// and what only Quartz has where it is by default.
fn arranged(given: [Option<&Vec<Value>>; 3]) -> [Vec<&'static str>; 3] {
    const HOME: [&[&str]; 3] = [
        &["power", "cpu", "memory", "disk", "battery", "network"],
        &["workspaces"],
        &["media", "volume", "weather", "tray", "keyboard", "clock"],
    ];
    let mut groups: [Vec<&str>; 3] = std::array::from_fn(|at| match given[at] {
        Some(list) => list
            .iter()
            .filter_map(Value::as_str)
            .filter_map(item)
            .collect(),
        None => HOME[at].to_vec(),
    });
    let mut seen = Vec::new();
    for group in &mut groups {
        group.retain(|name| {
            let new = !seen.contains(name);
            seen.push(*name);
            new
        });
    }
    for (group, home) in groups.iter_mut().zip(HOME) {
        group.extend(home.iter().filter(|name| !seen.contains(name)));
    }
    // Before the power button if that's last, and else at the end.
    let end = groups[2].len();
    let last_is_power = groups[2].last() == Some(&"power");
    let at = end - usize::from(last_is_power);
    let widgets = widget::ALL.iter().map(|spec| spec.name);
    groups[2].splice(at..at, ["limits"].into_iter().chain(widgets));
    groups
}

/// Where a setting is in the settings window.
fn row_of(path: &str) -> Option<(&'static str, &'static Row)> {
    pages().iter().find_map(|page| {
        page.groups.iter().find_map(|group| {
            let row = group.rows.iter().find(|row| row.path == path)?;
            let title = if group.title.is_empty() {
                page.label
            } else {
                group.title
            };
            Some((title, row))
        })
    })
}

/// What a setting is called there.
fn label(path: &str) -> String {
    if let Some(one) = colors::NAMES.iter().find(|one| one.path == path) {
        return format!("Colour of {}", one.label.to_lowercase());
    }
    let lists = widget::ALL.iter().flat_map(|spec| spec.options);
    let list = lists.filter_map(|one| match one.kind {
        widget::Kind::List {
            path: of, label, ..
        } if of == path => Some(label),
        _ => None,
    });
    if let Some(label) = list.last() {
        return label.into();
    }
    match path {
        "theme.preset" => return label(presets::FAMILY),
        "theme.darkBackdropPreset" => return label(presets::DARK),
        "theme.lightBackdropPreset" => return label(presets::LIGHT),
        _ => {}
    }
    if let Some(item) = path.strip_prefix("sections.").and_then(Item::named) {
        return form::item_name(item).into();
    }
    match row_of(path) {
        Some((title, row)) if title.eq_ignore_ascii_case(row.label) => title.into(),
        Some((title, row)) => format!("{title} > {}", row.label),
        None => path.into(),
    }
}

/// What a value is called there.
fn valued(path: &str, value: &Value) -> String {
    let named = match row_of(path).map(|(_, row)| row.control) {
        Some(Control::Choice(all)) => {
            let mut all = all.iter();
            all.find(|(one, _)| form::chosen(one) == *value)
                .map(|(_, name)| (*name).to_owned())
        }
        _ => None,
    };
    if let Value::Bool(on) = value
        && path.starts_with("sections.")
    {
        return if *on { "On the bar" } else { "Hidden" }.into();
    }
    named.unwrap_or_else(|| said(value))
}

fn said(value: &Value) -> String {
    match value {
        Value::Null => "none".into(),
        Value::Bool(true) => "on".into(),
        Value::Bool(false) => "off".into(),
        Value::String(text) if text.is_empty() => "none".into(),
        Value::String(text) => text.clone(),
        Value::Number(number) => {
            let number = number.as_f64().unwrap_or_default();
            format!("{}", (number * 100.0).round() / 100.0)
        }
        other => {
            let text = other.to_string().replace('"', "");
            if text.len() > 60 {
                format!("{}…", text.chars().take(60).collect::<String>())
            } else {
                text
            }
        }
    }
}

/// What showing a widget does, if this is its switch and it takes over a part of Windows.
fn shows_taking(path: &str) -> Option<&'static str> {
    widget::ALL
        .iter()
        .find(|spec| spec.show_path == path)?
        .takes
}

/// Whether a setting with this value takes over a part of Windows, takes the focus or asks someone on the internet.
fn takes_over(path: &str, value: &Value) -> Option<&'static str> {
    let on = *value == true;
    Some(match path {
        _ if path.starts_with("keys.") && value != "" => "takes a key away from other programs",
        _ if *value != false && shows_taking(path).is_some() => return shows_taking(path),
        "bar.reserveSpace" if on => "keeps windows off the bar's space",
        "bar.holdFocus" if on => "takes the focus from borderless games",
        "bar.clickThrough" if on => "lets every click go through the bar",
        "autoTiling" if on => "arranges your windows",
        "weather.findByIp" if on => "tells geojs.io your internet address",
        "clock.calendars" if value.as_str().is_some_and(|given| given.contains("://")) => {
            "asks an address every half hour"
        }
        "limits.address" if value != "" => "asks an address every few minutes",
        _ => return None,
    })
}

/// Fills in what would be different.
fn compare(current: &str, plan: &mut Plan) {
    let all = |text: &str| {
        let settings = Settings::read(text).0;
        let value = serde_json::to_value(settings).expect("it's plain data");
        let mut all = Vec::new();
        leaves(&value, String::new(), &mut all);
        // Each colour is a line of its own.
        let colours = form::value(&Settings::read(text).0, "theme.colors");
        all.retain(|(path, _)| path != "theme.colors" && !path.starts_with("arrangement."));
        for one in &colors::NAMES {
            let value = colours.get(one.name).cloned().unwrap_or(Value::Null);
            all.push((one.path.to_owned(), value));
        }
        all
    };
    let (before, after) = (all(current), all(&plan.text));
    for ((path, old), (_, new)) in before.iter().zip(&after) {
        if old == new {
            continue;
        }
        let mut line = format!(
            "{}: {} → {}",
            label(path),
            valued(path, old),
            valued(path, new)
        );
        let hidden = path
            .strip_prefix("sections.")
            .filter(|_| *new == false)
            .and_then(Item::named);
        if hidden
            .and_then(Item::widget)
            .is_some_and(|spec| spec.through)
        {
            line += ", and the click-through icon goes with them";
        }
        if let Some(why) = takes_over(path, new) {
            plan.takes_over.push(format!("{}: {why}", label(path)));
        }
        plan.changes.push(line);
    }
    let arrangement = |text: &str| Settings::read(text).0.arrangement;
    if arrangement(current) != arrangement(&plan.text) {
        let names = |text: &str| {
            let groups = arrangement(text).groups();
            let group = |items: &Vec<Item>| {
                let names = items.iter().map(|item| form::item_name(*item));
                names.collect::<Vec<_>>().join(", ")
            };
            groups.iter().map(group).collect::<Vec<_>>().join(" | ")
        };
        plan.changes
            .push(format!("Arrangement of the bar: {}", names(&plan.text)));
    }
}

#[cfg(test)]
#[path = "import_tests.rs"]
mod tests;
