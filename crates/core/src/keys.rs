//! Key combinations, what they can be set for, and what can be wrong with one.

use crate::hidden::unfinished_setting;
use crate::settings::Keys;
use serde::{Deserialize, Serialize};
use std::fmt;

/// A key with what's held down for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Combo {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// As Windows numbers them. 0 while only the others are held.
    pub key: u16,
}

/// Every key with a name but letters, digits and the numbered ones: the name, its number, and whether it works alone. Those
/// that type or move something in every program don't.
const NAMED: &[(&str, u16, bool)] = &[
    ("Backspace", 0x08, false),
    ("Tab", 0x09, false),
    ("Enter", 0x0d, false),
    ("Pause", 0x13, true),
    ("Escape", 0x1b, false),
    ("Space", 0x20, false),
    ("PageUp", 0x21, true),
    ("PageDown", 0x22, true),
    ("End", 0x23, true),
    ("Home", 0x24, true),
    ("Left", 0x25, false),
    ("Up", 0x26, false),
    ("Right", 0x27, false),
    ("Down", 0x28, false),
    ("PrintScreen", 0x2c, true),
    ("Insert", 0x2d, true),
    ("Delete", 0x2e, false),
    ("NumMultiply", 0x6a, false),
    ("NumAdd", 0x6b, false),
    ("NumSubtract", 0x6d, false),
    ("NumDecimal", 0x6e, false),
    ("NumDivide", 0x6f, false),
    ("ScrollLock", 0x91, true),
    ("VolumeMute", 0xad, true),
    ("VolumeDown", 0xae, true),
    ("VolumeUp", 0xaf, true),
    ("MediaNext", 0xb0, true),
    ("MediaPrevious", 0xb1, true),
    ("MediaStop", 0xb2, true),
    ("MediaPlayPause", 0xb3, true),
    (";", 0xba, false),
    ("=", 0xbb, false),
    (",", 0xbc, false),
    ("-", 0xbd, false),
    (".", 0xbe, false),
    ("/", 0xbf, false),
    ("`", 0xc0, false),
    ("[", 0xdb, false),
    ("\\", 0xdc, false),
    ("]", 0xdd, false),
    ("'", 0xde, false),
    ("<", 0xe2, false),
];

/// The keys that are only held: Shift, Ctrl, Alt and Win, either side of each.
pub fn is_held(key: u16) -> bool {
    matches!(key, 0x10..=0x12 | 0x5b | 0x5c | 0xa0..=0xa5)
}

fn key_name(key: u16) -> Option<String> {
    Some(match key {
        0x30..=0x39 | 0x41..=0x5a => char::from(key as u8).to_string(),
        0x60..=0x69 => format!("Num{}", key - 0x60),
        0x70..=0x87 => format!("F{}", key - 0x6f),
        _ => NAMED
            .iter()
            .find(|(_, number, _)| *number == key)?
            .0
            .to_owned(),
    })
}

fn key_number(name: &str) -> Option<u16> {
    if let [letter] = name.as_bytes()
        && letter.is_ascii_alphanumeric()
    {
        return Some(letter.to_ascii_uppercase().into());
    }
    if let Some((_, number, _)) = NAMED
        .iter()
        .find(|(other, ..)| other.eq_ignore_ascii_case(name))
    {
        return Some(*number);
    }
    let after = |start: &str| {
        let (head, digits) = name.split_at_checked(start.len())?;
        let number = digits.bytes().all(|digit| digit.is_ascii_digit());
        let fits = head.eq_ignore_ascii_case(start) && number;
        fits.then(|| digits.parse::<u16>().ok()).flatten()
    };
    if let Some(digit) = after("Num").filter(|digit| *digit <= 9) {
        return Some(0x60 + digit);
    }
    after("F")
        .filter(|number| (1..=24).contains(number))
        .map(|number| 0x6f + number)
}

impl Combo {
    /// Reads what `Display` writes, like `Ctrl+Alt+M`. In any case and order.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut combo = Self::default();
        let mut parts: Vec<_> = text.split('+').map(str::trim).collect();
        let last = parts.pop().unwrap_or_default();
        for part in parts {
            let held = match part.to_ascii_lowercase().as_str() {
                "ctrl" => &mut combo.ctrl,
                "alt" => &mut combo.alt,
                "shift" => &mut combo.shift,
                "win" => &mut combo.win,
                _ => return Err(format!("\"{part}\" isn't Ctrl, Alt, Shift or Win")),
            };
            *held = true;
        }
        combo.key = key_number(last).ok_or_else(|| format!("there's no key \"{last}\""))?;
        combo.usable().map(|()| combo)
    }

    /// Whether it can be taken from every other program without anyone missing it.
    pub fn usable(self) -> Result<(), String> {
        let alone = (0x70..=0x87).contains(&self.key)
            || NAMED
                .iter()
                .any(|(_, number, alone)| *number == self.key && *alone);
        if key_name(self.key).is_none() {
            Err("that key can't be used".into())
        } else if !alone && !(self.ctrl || self.alt || self.win) {
            Err("it needs Ctrl, Alt or Win with it".into())
        } else {
            Ok(())
        }
    }

    /// The parts to write between pluses, with the name of the key from `name`, as that differs per keyboard.
    pub fn text(self, name: impl Fn(u16) -> Option<String>) -> String {
        let held = [
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
            (self.win, "Win"),
        ];
        let held = held
            .iter()
            .filter(|(on, _)| *on)
            .map(|(_, name)| (*name).to_owned());
        held.chain(name(self.key).or_else(|| key_name(self.key)))
            .collect::<Vec<_>>()
            .join("+")
    }
}

impl fmt::Display for Combo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text(|_| None))
    }
}

/// A combination as it's in the file: a text, which is empty for none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Bound(pub Option<Combo>);

impl Serialize for Bound {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&self.0.map(|combo| combo.to_string()).unwrap_or_default())
    }
}

impl<'de> Deserialize<'de> for Bound {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let text = String::deserialize(from)?;
        if text.trim().is_empty() {
            return Ok(Self(None));
        }
        Combo::parse(&text)
            .map(|combo| Self(Some(combo)))
            .map_err(serde::de::Error::custom)
    }
}

/// What a key can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    ClickThrough,
    ToggleBar,
    MoveBar,
    OpenSettings,
    Mute,
    VolumeUp,
    VolumeDown,
    PlayPause,
    Next,
    Previous,
    OpenVolume,
    OpenPlayer,
    OpenCalendar,
    OpenNetwork,
    OpenSystem,
    OpenPower,
    OpenLimits,
    OpenTray,
    OpenTiling,
    AutoTiling,
    NextLayout,
    PreviousLayout,
    ResetLayout,
    ToggleTimer,
    ToggleFocus,
}

impl Shortcut {
    pub const ALL: [Self; 25] = [
        Self::ClickThrough,
        Self::ToggleBar,
        Self::OpenSettings,
        Self::Mute,
        Self::VolumeUp,
        Self::VolumeDown,
        Self::PlayPause,
        Self::Next,
        Self::Previous,
        Self::OpenVolume,
        Self::OpenPlayer,
        Self::OpenCalendar,
        Self::OpenNetwork,
        Self::OpenSystem,
        Self::OpenPower,
        Self::OpenLimits,
        Self::OpenTray,
        Self::OpenTiling,
        Self::AutoTiling,
        Self::NextLayout,
        Self::PreviousLayout,
        Self::ResetLayout,
        Self::ToggleTimer,
        Self::ToggleFocus,
        Self::MoveBar,
    ];

    /// Its setting.
    pub const fn path(self) -> &'static str {
        match self {
            Self::ClickThrough => "keys.clickThrough",
            Self::ToggleBar => "keys.toggleBar",
            Self::MoveBar => "keys.moveBar",
            Self::OpenSettings => "keys.openSettings",
            Self::Mute => "keys.mute",
            Self::VolumeUp => "keys.volumeUp",
            Self::VolumeDown => "keys.volumeDown",
            Self::PlayPause => "keys.playPause",
            Self::Next => "keys.next",
            Self::Previous => "keys.previous",
            Self::OpenVolume => "keys.openVolume",
            Self::OpenPlayer => "keys.openPlayer",
            Self::OpenCalendar => "keys.openCalendar",
            Self::OpenNetwork => "keys.openNetwork",
            Self::OpenSystem => "keys.openSystem",
            Self::OpenPower => "keys.openPower",
            Self::OpenLimits => "keys.openLimits",
            Self::OpenTray => "keys.openTray",
            Self::OpenTiling => "keys.openTiling",
            Self::AutoTiling => "keys.autoTiling",
            Self::NextLayout => "keys.nextLayout",
            Self::PreviousLayout => "keys.previousLayout",
            Self::ResetLayout => "keys.resetLayout",
            Self::ToggleTimer => "keys.toggleTimer",
            Self::ToggleFocus => "keys.toggleFocus",
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::ClickThrough => "Click-through",
            Self::ToggleBar => "Hide or show the bar",
            Self::MoveBar => "Move the bar to the top or bottom",
            Self::OpenSettings => "Open the settings",
            Self::Mute => "Mute",
            Self::VolumeUp => "Volume up",
            Self::VolumeDown => "Volume down",
            Self::PlayPause => "Play or pause",
            Self::Next => "Next",
            Self::Previous => "Previous",
            Self::OpenVolume => "Volume and devices",
            Self::OpenPlayer => "Player",
            Self::OpenCalendar => "Calendar, timers and to-do",
            Self::OpenNetwork => "Network",
            Self::OpenSystem => "Processor",
            Self::OpenPower => "Power",
            Self::OpenLimits => "AI limits",
            Self::OpenTray => "Tray",
            Self::OpenTiling => "Layouts",
            Self::AutoTiling => "Turn auto tiling on or off",
            Self::NextLayout => "Next layout",
            Self::PreviousLayout => "Previous layout",
            Self::ResetLayout => "Put windows back",
            Self::ToggleTimer => "Start or pause a timer",
            Self::ToggleFocus => "Start or stop focus",
        }
    }

    /// Whether holding the key does it again and again.
    pub fn repeats(self) -> bool {
        matches!(self, Self::VolumeUp | Self::VolumeDown)
    }
}

impl Keys {
    pub fn of(&self, shortcut: Shortcut) -> Option<Combo> {
        if unfinished_setting(shortcut.path()) {
            return None;
        }
        match shortcut {
            Shortcut::ClickThrough => self.click_through,
            Shortcut::ToggleBar => self.toggle_bar,
            Shortcut::MoveBar => self.move_bar,
            Shortcut::OpenSettings => self.open_settings,
            Shortcut::Mute => self.mute,
            Shortcut::VolumeUp => self.volume_up,
            Shortcut::VolumeDown => self.volume_down,
            Shortcut::PlayPause => self.play_pause,
            Shortcut::Next => self.next,
            Shortcut::Previous => self.previous,
            Shortcut::OpenVolume => self.open_volume,
            Shortcut::OpenPlayer => self.open_player,
            Shortcut::OpenCalendar => self.open_calendar,
            Shortcut::OpenNetwork => self.open_network,
            Shortcut::OpenSystem => self.open_system,
            Shortcut::OpenPower => self.open_power,
            Shortcut::OpenLimits => self.open_limits,
            Shortcut::OpenTray => self.open_tray,
            Shortcut::OpenTiling => self.open_tiling,
            Shortcut::AutoTiling => self.auto_tiling,
            Shortcut::NextLayout => self.next_layout,
            Shortcut::PreviousLayout => self.previous_layout,
            Shortcut::ResetLayout => self.reset_layout,
            Shortcut::ToggleTimer => self.toggle_timer,
            Shortcut::ToggleFocus => self.toggle_focus,
        }
        .0
    }
}

/// A combination GlazeWM uses. It can tell the left from the right key, and Windows can't for ours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Foreign {
    pub combo: Combo,
    /// Only with these, like `right Alt`.
    pub side: Option<&'static str>,
}

/// The combinations in GlazeWM's settings file that always work, so without those of its modes. GlazeWM takes them before
/// Windows looks at ours, and doesn't tell anyone, so reading them is the only way to know.
pub fn of_glazewm(yaml: &str) -> Vec<Foreign> {
    let (mut ours, mut inside) = (false, false);
    let mut found = Vec::new();
    for line in yaml.lines() {
        let text = line.trim_start();
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        if !line.starts_with([' ', '\t', '-']) {
            (ours, inside) = (text.starts_with("keybindings:"), false);
            continue;
        }
        let text = text
            .strip_prefix("- ")
            .filter(|rest| rest.starts_with("bindings:"))
            .unwrap_or(text);
        let list = match text.strip_prefix("bindings:") {
            Some(list) => {
                inside = true;
                list
            }
            // Another name ends the list, and a list goes on over lines otherwise.
            None if text.trim_start_matches("- ").starts_with("commands:") => {
                inside = false;
                continue;
            }
            None => text,
        };
        if !(ours && inside) {
            continue;
        }
        // What's between quotes, or without any what's between the commas.
        let list = list.split(" #").next().unwrap_or_default();
        let items = list
            .split(',')
            .map(|item| item.trim_matches([' ', '[', ']', '"', '\'', '-', '\t']));
        found.extend(items.filter_map(foreign));
    }
    found
}

fn foreign(text: &str) -> Option<Foreign> {
    let mut combo = Combo::default();
    let mut side = None;
    for part in text.split('+') {
        let part = part.trim().to_ascii_lowercase().replace('_', "");
        match part.as_str() {
            "ctrl" | "control" | "lctrl" | "rctrl" => combo.ctrl = true,
            "alt" | "menu" | "lalt" | "ralt" | "lmenu" | "rmenu" => combo.alt = true,
            "shift" | "lshift" | "rshift" => combo.shift = true,
            "win" | "lwin" | "rwin" | "cmd" | "lcmd" | "rcmd" => combo.win = true,
            _ => {
                let name = match part.as_str() {
                    "return" => "enter",
                    "add" | "numpadadd" => "numadd",
                    "subtract" | "numpadsubtract" => "numsubtract",
                    "multiply" | "numpadmultiply" => "nummultiply",
                    "divide" | "numpaddivide" => "numdivide",
                    "decimal" | "numpaddecimal" => "numdecimal",
                    "medianexttrack" => "medianext",
                    "mediaprevtrack" => "mediaprevious",
                    "oemsemicolon" => ";",
                    "oemplus" => "=",
                    "oemcomma" => ",",
                    "oemminus" => "-",
                    "oemperiod" => ".",
                    "oemquestion" => "/",
                    "oemtilde" => "`",
                    "oemopenbrackets" => "[",
                    "oempipe" => "\\",
                    "oemclosebrackets" => "]",
                    "oemquotes" => "'",
                    "oem102" => "<",
                    name => name
                        .strip_prefix("numpad")
                        .or_else(|| name.strip_prefix('d').filter(|digit| digit.len() == 1))
                        .unwrap_or(name),
                };
                let number = key_number(name)?;
                combo.key = if part.starts_with("numpad") && name.len() == 1 {
                    number + 0x30
                } else {
                    number
                };
            }
        }
        side = side.or(match part.as_str() {
            "ralt" | "rmenu" => Some("right Alt"),
            "lalt" | "lmenu" => Some("left Alt"),
            "rctrl" => Some("right Ctrl"),
            "lctrl" => Some("left Ctrl"),
            "rshift" => Some("right Shift"),
            "lshift" => Some("left Shift"),
            "rwin" => Some("right Win"),
            "lwin" => Some("left Win"),
            _ => None,
        });
    }
    (combo.key != 0).then_some(Foreign { combo, side })
}

/// What's wrong with each key that's set, if anything: `refused` are those Windows didn't give us.
pub fn problems(keys: &Keys, refused: &[Shortcut], glazewm: &[Foreign]) -> Vec<(Shortcut, String)> {
    let problem = |shortcut: Shortcut| {
        let combo = keys.of(shortcut)?;
        let twin = Shortcut::ALL
            .into_iter()
            .find(|other| *other != shortcut && keys.of(*other) == Some(combo));
        let theirs = glazewm.iter().find(|theirs| theirs.combo == combo);
        let text = if let Some(twin) = twin {
            format!("Also set for \"{}\"", twin.name())
        } else if refused.contains(&shortcut) {
            "Another program has it already".into()
        } else {
            match theirs?.side {
                Some(side) => format!("GlazeWM has it, with the {side}"),
                None => "GlazeWM has it already".into(),
            }
        };
        Some((shortcut, text))
    };
    Shortcut::ALL.into_iter().filter_map(problem).collect()
}

/// What a key does while a combination is being recorded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Recorded {
    /// Not there yet: only what's held so far.
    Held(Combo),
    Done(Combo),
    /// It can't be this one, and why.
    No(String),
    Clear,
    Cancel,
    /// On to the next one, or back.
    Leave,
}

/// Escape, Backspace, Delete and Tab can't be set alone, so alone they're for the window itself. With something held they're
/// recorded like any other, and so is what's a shortcut in the window otherwise.
pub fn record(combo: Combo) -> Recorded {
    let bare = !(combo.ctrl || combo.alt || combo.win);
    match combo.key {
        key if key == 0 || is_held(key) => Recorded::Held(Combo { key: 0, ..combo }),
        0x1b if bare => Recorded::Cancel,
        0x08 | 0x2e if bare => Recorded::Clear,
        0x09 if bare => Recorded::Leave,
        _ => match combo.usable() {
            Ok(()) => Recorded::Done(combo),
            Err(why) => Recorded::No(why),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    fn combo(text: &str) -> Combo {
        Combo::parse(text).unwrap()
    }

    #[test]
    fn every_key_reads_back_as_it_was_written() {
        for key in 0..=0xff {
            let combo = Combo {
                ctrl: true,
                shift: key % 2 == 0,
                key,
                ..Combo::default()
            };
            if key_name(key).is_some() {
                assert_eq!(Combo::parse(&combo.to_string()), Ok(combo));
            } else {
                assert!(combo.usable().is_err());
            }
        }
    }

    #[test]
    fn case_and_order_do_not_matter() {
        assert_eq!(combo("shift + ALT+ctrl+m").to_string(), "Ctrl+Alt+Shift+M");
        assert_eq!(combo("pageup").to_string(), "PageUp");
        assert_eq!(combo("win+num0").key, 0x60);
        assert_eq!(combo("f24").key, 0x87);
    }

    #[test]
    fn what_everyone_types_cannot_be_taken() {
        for text in [
            "M", "Shift+M", "Left", "Space", "Tab", "Delete", "1", "Num1",
        ] {
            assert!(Combo::parse(text).unwrap_err().contains("needs"), "{text}");
        }
        for text in [
            "",
            "+",
            "Ctrl+",
            "Ctrl",
            "Hyper+M",
            "Ctrl+F25",
            "Ctrl+F0",
            "Ctrl+Nope",
        ] {
            assert!(Combo::parse(text).is_err(), "{text}");
        }
        for text in [
            "F9",
            "Shift+F9",
            "PageUp",
            "Shift+PageUp",
            "Pause",
            "MediaPlayPause",
        ] {
            assert!(Combo::parse(text).is_ok(), "{text}");
        }
    }

    #[test]
    fn nothing_is_set_by_default() {
        let keys = Settings::default().keys;
        assert!(Shortcut::ALL.iter().all(|s| keys.of(*s).is_none()));
    }

    #[test]
    fn each_shortcut_is_its_own_setting() {
        for (index, shortcut) in Shortcut::ALL.into_iter().enumerate() {
            let text = format!("Ctrl+{}", char::from(b'A' + index as u8));
            let file = Settings::edit("", shortcut.path(), serde_json::json!(text)).unwrap();
            let keys = Settings::read(&file).0.keys;
            for other in Shortcut::ALL {
                let done = !unfinished_setting(shortcut.path());
                let wanted = (other == shortcut && done).then(|| combo(&text));
                assert_eq!(keys.of(other), wanted, "{other:?}");
            }
        }
        assert!(Settings::edit("", "keys.mute", serde_json::json!("M")).is_err());
        let (settings, ignored) = Settings::read(r#"{"keys":{"mute":"M","next":"F9"}}"#);
        assert_eq!(
            (settings.keys.next.0, ignored.len()),
            (Some(combo("F9")), 1)
        );
        assert!(ignored[0].contains("keys.mute") && ignored[0].contains("needs Ctrl"));
    }

    #[test]
    fn problems_name_who_else_has_it() {
        let keys = Settings::read(
            r#"{"keys":{"mute":"Ctrl+M","next":"ctrl+m","previous":"F9","playPause":"Alt+C","volumeUp":"Alt+D","volumeDown":"F7"}}"#,
        )
        .0
        .keys;
        let glazewm = of_glazewm("keybindings:\n  - bindings: ['ralt+c', 'alt+d']");
        let found = problems(&keys, &[Shortcut::Next, Shortcut::Previous], &glazewm);
        let of = |shortcut| {
            found
                .iter()
                .find(|(other, _)| *other == shortcut)
                .map(|(_, text)| text.as_str())
        };
        assert_eq!(of(Shortcut::Mute), Some("Also set for \"Next\""));
        assert_eq!(of(Shortcut::Next), Some("Also set for \"Mute\""));
        assert_eq!(
            of(Shortcut::Previous),
            Some("Another program has it already")
        );
        assert_eq!(
            of(Shortcut::PlayPause),
            Some("GlazeWM has it, with the right Alt")
        );
        assert_eq!(of(Shortcut::VolumeUp), Some("GlazeWM has it already"));
        assert_eq!(
            (of(Shortcut::VolumeDown), of(Shortcut::ClickThrough)),
            (None, None)
        );
    }

    #[test]
    fn glazewm_keys_are_read_in_every_way_they_are_written() {
        let found = of_glazewm(
            r#"
general:
  startup_commands: ["shell-exec a.exe"]
binding_modes:
  - name: "resize"
    keybindings:
      - commands: ["resize --width -2%"]
        bindings: ["h", "alt+left"]
keybindings:
  # - commands: ["close"]
  #   bindings: ["alt+shift+x"]
  - commands: ["move --direction left"]
    bindings: ["ralt+shift+a", 'lctrl+page_up'] # ["alt+k"]
  - bindings:
      - alt+1
      - 'ctrl+numpad1'
    commands: ["alt+z"]
  - commands:
      [
        "alt+y",
      ]
    bindings:
      [
        "win+oem_plus",
        "alt+d5",
      ]
"#,
        );
        let texts: Vec<_> = found
            .iter()
            .map(|f| (f.combo.to_string(), f.side))
            .collect();
        let wanted = [
            ("Alt+Shift+A", Some("right Alt")),
            ("Ctrl+PageUp", Some("left Ctrl")),
            ("Alt+1", None),
            ("Ctrl+Num1", None),
            ("Win+=", None),
            ("Alt+5", None),
        ];
        assert_eq!(texts, wanted.map(|(text, side)| (text.to_owned(), side)));
        assert!(of_glazewm("not: [yaml").is_empty());
    }

    #[test]
    fn recording_leaves_the_window_its_own_keys() {
        let press = |ctrl, shift, key| {
            record(Combo {
                ctrl,
                shift,
                key,
                ..Combo::default()
            })
        };
        assert_eq!(press(false, false, 0x1b), Recorded::Cancel);
        assert_eq!(press(false, true, 0x09), Recorded::Leave);
        assert_eq!(press(false, false, 0x08), Recorded::Clear);
        assert_eq!(press(false, false, 0x2e), Recorded::Clear);
        // Undo and the next page, if it weren't for the recording.
        assert_eq!(press(true, false, 0x5a), Recorded::Done(combo("Ctrl+Z")));
        assert_eq!(press(true, false, 0x09), Recorded::Done(combo("Ctrl+Tab")));
        assert!(matches!(press(false, true, 0x41), Recorded::No(_)));
        assert!(
            matches!(press(true, true, 0x11), Recorded::Held(held) if held.ctrl && held.key == 0)
        );
    }
}
