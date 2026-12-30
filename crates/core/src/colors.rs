//! The owner's own colours on top of a preset, kept for each preset, by neosoft's names. A value is a colour, or points at another colour of the
//! theme or of a palette, as `var(--accent)` or just `accent`.

use crate::{color::Rgb, palettes::PALETTES, presets::Theme};
use std::collections::BTreeMap;

/// What's in `theme.colors`.
pub type Colors = BTreeMap<String, String>;

pub struct Named {
    pub name: &'static str,
    /// Its setting.
    pub path: &'static str,
    pub label: &'static str,
    get: fn(&Theme) -> (Rgb, f32),
    set: fn(&mut Theme, Rgb, f32),
}

impl Named {
    /// The colour and how opaque it is, which only the two behind the islands aren't quite.
    pub fn of(&self, theme: &Theme) -> (Rgb, f32) {
        (self.get)(theme)
    }

    pub fn is_see_through(&self) -> bool {
        self.name.starts_with("bg-")
    }
}

macro_rules! named {
    ($name:literal, $label:literal, $($field:tt)+) => {
        Named {
            name: $name,
            path: concat!("theme.colors.", $name),
            label: $label,
            get: |theme| (theme.$($field)+, 1.0),
            set: |theme, rgb, _| theme.$($field)+ = rgb,
        }
    };
}

macro_rules! behind {
    ($name:literal, $label:literal, $field:ident) => {
        Named {
            name: $name,
            path: concat!("theme.colors.", $name),
            label: $label,
            get: |theme| theme.$field,
            set: |theme, rgb, alpha| theme.$field = (rgb, alpha),
        }
    };
}

/// The theme's colour of this name, if it has one.
pub fn of(theme: &Theme, name: &str) -> Option<Rgb> {
    NAMES
        .iter()
        .find(|named| named.name == name)
        .map(|named| (named.get)(theme).0)
}

/// In the order the settings show them.
pub const NAMES: [Named; 32] = [
    named!("text", "Text", text),
    named!("accent", "Accent", accent),
    named!("bg", "Background", bg),
    named!("muted", "Muted", muted),
    behind!("bg-focused", "Behind, in focus", bg_focused),
    behind!("bg-unfocused", "Behind, others", bg_unfocused),
    named!("icon", "Icons", icon),
    named!("ws-1", "Workspace 1", ws[0]),
    named!("ws-2", "Workspace 2", ws[1]),
    named!("ws-3", "Workspace 3", ws[2]),
    named!("ws-4", "Workspace 4", ws[3]),
    named!("ws-5", "Workspace 5", ws[4]),
    named!("process", "Windows", process),
    named!("focused-process", "Focused window", focused_process),
    named!("tiling-direction", "Direction", tiling_direction),
    named!("paused", "Paused", paused),
    named!("click-through", "Click-through", click_through),
    named!("cpu", "Processor", cpu),
    named!("cpu-high-usage", "Processor, high", cpu_high_usage),
    named!("memory", "Memory", memory),
    named!("memory-high-usage", "Memory, high", memory_high_usage),
    named!("disk", "Disk", disk),
    named!("disk-high-usage", "Disk, high", disk_high_usage),
    named!("battery-good", "Battery, good", battery_good),
    named!("battery-mid", "Battery, middle", battery_mid),
    named!("battery-low", "Battery, low", battery_low),
    named!("network", "Network", network),
    named!("weather", "Weather", weather),
    named!("keyboard", "Keyboard layout", keyboard),
    named!("volume-start", "Volume, low end", volume_start),
    named!("volume-end", "Volume, high end", volume_end),
    named!("volume-inner", "Volume inside", volume_inner),
];

pub fn named(name: &str) -> Option<&'static Named> {
    NAMES.iter().find(|one| one.name == name)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Rgb(Rgb, Option<f32>),
    /// The name of a colour of the theme or of a palette.
    Like(String, Option<f32>),
}

/// How a colour is written in the settings.
pub fn hex(rgb: Rgb) -> String {
    format!("#{:06x}", rgb.0)
}

/// As `#rgb`, `#rrggbb`, `#rrggbbaa`, neosoft's `H S% L%`, or the name of another, each but the hex ones with `/ alpha`.
pub fn parse(text: &str) -> Option<Value> {
    let text = text.trim();
    if let Some(digits) = text.strip_prefix('#') {
        if !digits.is_ascii() || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let number = |from: &str| u32::from_str_radix(from, 16).ok();
        return match digits.len() {
            3 => {
                let all: String = digits.chars().flat_map(|c| [c, c]).collect();
                Some(Value::Rgb(Rgb(number(&all)?), None))
            }
            6 => Some(Value::Rgb(Rgb(number(digits)?), None)),
            8 => {
                let alpha = number(&digits[6..])? as f32 / 255.0;
                Some(Value::Rgb(Rgb(number(&digits[..6])?), Some(alpha)))
            }
            _ => None,
        };
    }
    let text = text
        .strip_prefix("hsl(")
        .and_then(|rest| rest.strip_suffix(')'))
        .unwrap_or(text);
    let (main, alpha) = match text.rsplit_once('/') {
        Some((main, alpha)) => {
            let alpha = alpha.trim();
            let alpha = match alpha.strip_suffix('%') {
                Some(percent) => percent.parse::<f32>().ok()? / 100.0,
                None => alpha.parse().ok()?,
            };
            if !(0.0..=1.0).contains(&alpha) {
                return None;
            }
            (main.trim(), Some(alpha))
        }
        None => (text, None),
    };
    let name = match main
        .strip_prefix("var(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        Some(inside) => Some(inside.trim().strip_prefix("--")?),
        None => (named(main).is_some() || palette(main).is_some()).then_some(main),
    };
    if let Some(name) = name {
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        return (!name.is_empty() && name.chars().all(plain))
            .then(|| Value::Like(name.to_owned(), alpha));
    }
    let mut parts = main.split_whitespace();
    let hue: f32 = parts.next()?.trim_end_matches("deg").parse().ok()?;
    let mut percent = || -> Option<f32> {
        let number: f32 = parts.next()?.strip_suffix('%')?.parse().ok()?;
        (0.0..=100.0).contains(&number).then_some(number / 100.0)
    };
    let (saturation, lightness) = (percent()?, percent()?);
    (hue.is_finite() && parts.next().is_none())
        .then(|| Value::Rgb(from_hsl(hue, saturation, lightness), alpha))
}

fn palette(name: &str) -> Option<Rgb> {
    let found = PALETTES.iter().find(|(other, _)| *other == name);
    found.map(|(_, rgb)| Rgb(*rgb))
}

/// Hue in degrees, saturation and lightness from 0 to 1.
pub fn from_hsl(hue: f32, saturation: f32, lightness: f32) -> Rgb {
    let chroma = saturation * lightness.min(1.0 - lightness);
    let channel = |offset: f32| {
        let k = (offset + hue.rem_euclid(360.0) / 30.0) % 12.0;
        let part = lightness - chroma * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0);
        (part * 255.0).round().clamp(0.0, 255.0) as u32
    };
    Rgb(channel(0.0) << 16 | channel(8.0) << 8 | channel(4.0))
}

pub fn to_hsl(rgb: Rgb) -> (f32, f32, f32) {
    let [r, g, b] = rgb.channels();
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let (lightness, chroma) = ((max + min) / 2.0, max - min);
    if chroma == 0.0 {
        return (0.0, 0.0, lightness);
    }
    let saturation = chroma / (1.0 - (2.0 * lightness - 1.0).abs());
    let sixth = if max == r {
        ((g - b) / chroma).rem_euclid(6.0)
    } else if max == g {
        (b - r) / chroma + 2.0
    } else {
        (r - g) / chroma + 4.0
    };
    (sixth * 60.0, saturation.min(1.0), lightness)
}

/// The colour and alpha a name has with these on top of the preset. None if it goes in a circle or leads nowhere.
fn follow(preset: &Theme, colors: &Colors, one: &Named, seen: usize) -> Option<(Rgb, f32)> {
    let usual = one.of(preset);
    let Some(value) = colors.get(one.name).and_then(|text| parse(text)) else {
        return Some(usual);
    };
    match value {
        Value::Rgb(rgb, alpha) => Some((rgb, alpha.unwrap_or(usual.1))),
        Value::Like(name, alpha) => {
            let (rgb, from) = match named(&name) {
                Some(other) if seen < NAMES.len() => follow(preset, colors, other, seen + 1)?,
                Some(_) => return None,
                None => (palette(&name)?, usual.1),
            };
            let alpha = alpha.unwrap_or(if one.is_see_through() { from } else { 1.0 });
            Some((rgb, alpha))
        }
    }
}

/// The preset with the owner's colours. What's read on the background stays readable, whatever is chosen.
pub fn apply(preset: &Theme, colors: &Colors) -> Theme {
    let mut theme = *preset;
    if colors.is_empty() {
        return theme;
    }
    for one in &NAMES {
        if let Some((rgb, alpha)) = follow(preset, colors, one, 0) {
            (one.set)(&mut theme, rgb, alpha);
        }
    }
    let bg = theme.bg;
    let new_bg = bg != preset.bg;
    let black_or_white = if Rgb(0xffffff).contrast(bg) > Rgb(0).contrast(bg) {
        Rgb(0xffffff)
    } else {
        Rgb(0)
    };
    // Texts, and the colours of the tabs and picked options of the settings, which have the background's on them.
    let floors = [
        ("text", 4.5),
        ("focused-process", 4.5),
        ("network", 4.5),
        ("weather", 4.5),
        ("keyboard", 4.5),
        ("accent", 2.0),
        ("ws-1", 2.0),
        ("ws-2", 2.0),
        ("ws-3", 2.0),
        ("ws-4", 2.0),
        ("ws-5", 2.0),
    ];
    for (name, floor) in floors {
        let one = named(name).expect("it's in the table");
        let (rgb, _) = one.of(&theme);
        if (new_bg || rgb != one.of(preset).0) && rgb.contrast(bg) < floor {
            let enough = (1..=20)
                .map(|step| rgb.mix(black_or_white, step as f32 / 20.0))
                .find(|mixed| mixed.contrast(bg) >= floor);
            (one.set)(&mut theme, enough.unwrap_or(black_or_white), 1.0);
        }
    }
    theme
}

/// Why this can't be the value of a colour of this name.
pub fn problem(name: &str, value: &str) -> Option<String> {
    if named(name).is_none() {
        return Some("there's no colour of that name".into());
    }
    match parse(value) {
        None => Some("it has to be a colour like #1e90ff, or the name of another".into()),
        Some(Value::Like(other, _)) if named(&other).is_none() && palette(&other).is_none() => {
            Some(format!("there's no colour called {other}"))
        }
        Some(_) => None,
    }
}

/// Takes out what goes in a circle, and says which.
pub fn repair(colors: &mut Colors) -> Vec<String> {
    let like = |colors: &Colors, name: &str| match colors.get(name).and_then(|text| parse(text)) {
        Some(Value::Like(other, _)) if named(&other).is_some() => Some(other),
        _ => None,
    };
    let circular: Vec<String> = colors
        .keys()
        .filter(|start| {
            let mut at = (*start).clone();
            (0..NAMES.len()).any(|_| match like(colors, &at) {
                Some(next) => {
                    at = next;
                    at == **start
                }
                None => false,
            })
        })
        .cloned()
        .collect();
    let said = circular
        .iter()
        .map(|name| format!("theme.colors.{name}: it goes in a circle, back to itself"));
    let said = said.collect();
    for name in &circular {
        colors.remove(name);
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::PRESETS;

    fn colors(all: &[(&str, &str)]) -> Colors {
        let own = |(name, value): &(&str, &str)| (name.to_string(), value.to_string());
        all.iter().map(own).collect()
    }

    #[test]
    fn every_way_of_writing_a_colour_is_read() {
        let rgb = |text| parse(text);
        assert_eq!(rgb("#1E90ff"), Some(Value::Rgb(Rgb(0x1e90ff), None)));
        assert_eq!(rgb("#fa0"), Some(Value::Rgb(Rgb(0xffaa00), None)));
        assert_eq!(rgb("0 100% 50%"), Some(Value::Rgb(Rgb(0xff0000), None)));
        assert_eq!(
            rgb("hsl(120 100% 25% / 40%)"),
            Some(Value::Rgb(Rgb(0x008000), Some(0.4)))
        );
        assert_eq!(
            rgb(" var(--ws-2) / 0.5"),
            Some(Value::Like("ws-2".into(), Some(0.5)))
        );
        assert_eq!(rgb("accent"), Some(Value::Like("accent".into(), None)));
        assert_eq!(
            rgb("var(--rp-love)"),
            Some(Value::Like("rp-love".into(), None))
        );
        for bad in [
            "",
            "#12",
            "#gggggg",
            "#ééé",
            "red",
            "1 2 3",
            "0 200% 50%",
            "var(accent)",
            "var(--)",
            "accent / 7",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        assert!(problem("accent", "var(--nope)").is_some());
        assert!(problem("nope", "#000000").is_some());
    }

    #[test]
    fn hsl_goes_there_and_back() {
        for preset in &PRESETS {
            for one in &NAMES {
                let (rgb, _) = one.of(preset);
                let (h, s, l) = to_hsl(rgb);
                assert_eq!(from_hsl(h, s, l), rgb, "{rgb:?}");
            }
        }
    }

    #[test]
    fn references_follow_the_theme() {
        let own = colors(&[
            ("cpu", "var(--ws-2)"),
            ("ws-2", "memory"),
            ("disk", "var(--rp-love)"),
            ("bg-focused", "var(--accent)"),
            ("bg-unfocused", "#10203080"),
        ]);
        for preset in &PRESETS {
            let theme = apply(preset, &own);
            assert_eq!((theme.cpu, theme.ws[1]), (preset.memory, preset.memory));
            assert_eq!(theme.disk, Rgb(0xeb6f93));
            assert_eq!(theme.bg_focused.0, preset.accent);
            assert_eq!(theme.bg_unfocused, (Rgb(0x102030), 128.0 / 255.0));
            assert_eq!(theme.name, preset.name);
        }
        assert_eq!(apply(&PRESETS[3], &Colors::new()), PRESETS[3]);
    }

    #[test]
    fn what_is_read_stays_readable() {
        for preset in &PRESETS {
            for bg in ["#000000", "#777777", "#ffffff"] {
                let theme = apply(
                    preset,
                    &colors(&[("bg", bg), ("text", "bg"), ("accent", "bg")]),
                );
                for text in [theme.text, theme.network, theme.weather, theme.keyboard] {
                    assert!(text.contrast(theme.bg) >= 4.5, "{} {bg}", preset.name);
                }
                assert!(theme.accent.contrast(theme.bg) >= 2.0);
            }
        }
    }

    #[test]
    fn circles_are_taken_out() {
        let mut own = colors(&[
            ("accent", "cpu"),
            ("cpu", "var(--memory)"),
            ("memory", "accent"),
            ("disk", "disk"),
            ("icon", "accent"),
        ]);
        // Even unrepaired, nothing hangs.
        assert_eq!(apply(&PRESETS[0], &own).accent, PRESETS[0].accent);
        assert_eq!(repair(&mut own).len(), 4);
        assert_eq!(own, colors(&[("icon", "accent")]));
    }
}
