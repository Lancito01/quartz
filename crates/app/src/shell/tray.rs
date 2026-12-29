//! The icons of the tray: who's asked for them, what's made of them for the bar and the flyout, and what's done to them there.
//! Only the owner's own copy stands in for the real tray, and only while its section is on.

use super::{App, Event, PRETENDING, system::STAND_IN_EVERY};
use crate::{bar::Pin, flyout::Input, panel::Hint, parts::Pictures, strip::Strip};
use quartz_core::{
    color::Rgb,
    flyout::{Kind, Sheet},
    form::STARTUP,
    layout::Hit,
    settings::{self, Item},
    startup::Startup,
    tray::{
        self, Icon, Nudge, PICTURE, Trouble, Zones,
        wire::{Click, Owner},
    },
};
use quartz_platform::{
    image::Picture,
    network::Watch,
    startup, takeover,
    tray::{Stand, Told},
};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Arc};
use windows::Win32::{
    Foundation::{POINT, RECT},
    UI::WindowsAndMessaging::GetCursorPos,
};
use windows_core::Result;

enum Source {
    Real(Stand),
    Pretend(#[allow(dead_code)] Watch),
    /// A copy that isn't the owner's, without a stand-in.
    Nobody,
}

/// One that's dragged on the flyout: where it would go, and how many rows there were at first.
struct Held {
    key: String,
    pinned: bool,
    index: usize,
    rows: [usize; 2],
}

#[derive(Default)]
pub struct Tray {
    source: Option<Source>,
    told: Told,
    /// Whether anything was told since it's on.
    known: bool,
    /// What everything was last made for, and all of it in the order it came.
    made_for: Option<(settings::Tray, u32)>,
    made: Vec<Pin>,
    of: Vec<Owner>,
    held: Option<Held>,
    /// Why it can't be turned on, as far as was seen when the settings opened.
    cannot: Option<Trouble>,
    pub startup: Startup,
    startup_trouble: Option<String>,
}

/// For tests: the icons there are, from the file `QUARTZ_TRAY` names, which can be changed.
fn stand_in(file: &str) -> Told {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let given: Value = serde_json::from_str(&text).unwrap_or_default();
    let icon = |(at, given): (usize, &Value)| {
        let text = |name: &str| given[name].as_str().unwrap_or_default().to_owned();
        let id = given["id"].as_u64().unwrap_or(at as u64) as u32;
        Icon {
            of: Owner::Of(0, id),
            window: 0,
            id,
            tip: text("tip"),
            program: text("program"),
            picture: given["color"].as_str().map(|color| disc(color, id)),
            callback: None,
            version: 0,
            hidden: false,
        }
    };
    let icons = given["icons"].as_array().into_iter().flatten();
    Told {
        icons: icons.enumerate().map(icon).collect(),
        trouble: match given["trouble"].as_str() {
            Some("taken") => Some(Trouble::Taken),
            Some("elevated") => Some(Trouble::Elevated),
            Some("failed") => Some(Trouble::Failed),
            _ => None,
        },
    }
}

/// A drawn icon: a disc or a rounded square with something cut out of it.
fn disc(color: &str, id: u32) -> Arc<Picture> {
    const SIDE: i32 = 32;
    let rgb = u32::from_str_radix(color.trim_start_matches('#'), 16);
    let rgb = Rgb(rgb.unwrap_or_default()).bytes();
    let mut pixels = Vec::new();
    for y in 0..SIDE {
        for x in 0..SIDE {
            let (dx, dy) = (x as f32 - 15.5, y as f32 - 15.5);
            let far = if id % 2 == 0 {
                dx.hypot(dy)
            } else {
                (dx.abs().powi(4) + dy.abs().powi(4)).powf(0.25)
            };
            let hole = match id % 3 {
                0 => dx.hypot(dy) - 5.0,
                1 => dx.abs().max(dy.abs()) - 4.0,
                _ => dx.abs() - 2.0,
            };
            let alpha = (15.0 - far).clamp(0.0, 1.0) * hole.clamp(0.0, 1.0);
            let part = |of: u8| (f32::from(of) * alpha).round() as u8;
            pixels.extend([
                part(rgb[2]),
                part(rgb[1]),
                part(rgb[0]),
                (255.0 * alpha).round() as u8,
            ]);
        }
    }
    let side = SIDE as u32;
    Arc::new(Picture {
        width: side,
        height: side,
        pixels,
        original: (side, side),
    })
}

fn stand_in_file() -> Option<String> {
    std::env::var("QUARTZ_TRAY").ok()
}

/// What the picture of an icon is known by on the flyout. Another picture has another name.
fn picture_key(pin: &Pin) -> Option<String> {
    let picture = pin.picture.as_ref()?;
    Some(format!("{} {:p}", pin.key, Arc::as_ptr(picture)))
}

impl App {
    /// Reads along only while the section is on. Gives whether something shows differently.
    pub(super) fn go_on_tray(&mut self) -> bool {
        if self.settings.is_hidden(Item::Tray) {
            if self.tray.source.is_none() {
                return false;
            }
            let (cannot, startup) = (self.tray.cannot, std::mem::take(&mut self.tray.startup));
            self.tray = Tray {
                cannot,
                startup,
                ..Tray::default()
            };
            self.files.log("the tray is off");
            return self.state.tray.take().is_some();
        }
        if self.tray.source.is_none() {
            let send = (self.send)();
            self.tray.source = Some(match (stand_in_file(), takeover::ask(cfg!(test))) {
                (Some(file), _) => {
                    let mut last = None;
                    let read = move || {
                        let told = stand_in(&file);
                        let other = last.as_ref() != Some(&told);
                        last = Some(told.clone());
                        other.then_some(told)
                    };
                    let send = move |told: Option<Told>| {
                        told.into_iter().for_each(|told| send(Event::Tray(told)));
                    };
                    Source::Pretend(Watch::start(STAND_IN_EVERY, read, send))
                }
                (None, Some(yes)) => {
                    self.files.log("the tray is on: Quartz stands in for it");
                    Source::Real(Stand::start(yes, move |told| send(Event::Tray(told))))
                }
                (None, None) => {
                    self.tray.known = true;
                    Source::Nobody
                }
            });
        }
        self.make_icons(false)
    }

    pub(super) fn take_tray(&mut self, told: Told) -> bool {
        // It can still come after it was turned off.
        if self.tray.source.is_none() {
            return false;
        }
        if told.trouble != self.tray.told.trouble
            && let Some(trouble) = told.trouble
        {
            self.files.log(&format!("the tray: {}", trouble.why()));
        }
        (self.tray.told, self.tray.known) = (told, true);
        self.make_icons(true)
    }

    /// Makes what's shown of what was told. Gives whether the bar or an open flyout has something else to show.
    fn make_icons(&mut self, told: bool) -> bool {
        let settings = &self.settings;
        let scales = self.strips.iter().map(|strip| strip.screen.scale);
        let scale = scales.fold(1.0, f32::max);
        let size = (PICTURE * settings.theme.font_size * scale).round() as u32;
        let made_for = (settings.tray.clone(), size);
        if !told && self.tray.made_for.as_ref() == Some(&made_for) {
            return false;
        }
        let same_look = self.tray.made_for.as_ref().is_some_and(|(before, of)| {
            (before.invert_icons, *of) == (settings.tray.invert_icons, size)
        });
        // Those that are as they were aren't made again.
        let mut before: HashMap<Owner, Pin> = self
            .tray
            .of
            .drain(..)
            .zip(self.tray.made.drain(..))
            .collect();
        let icons = &self.tray.told.icons;
        for (icon, key) in icons.iter().zip(tray::keys(icons)) {
            let old = before.remove(&icon.of).filter(|_| same_look);
            let picture = match (&icon.picture, old) {
                (Some(whole), Some(old))
                    if old.whole.as_ref().is_some_and(|it| Arc::ptr_eq(it, whole)) =>
                {
                    old.picture
                }
                (whole, _) => whole.as_ref().and_then(|whole| {
                    let sized = whole.sized(size).ok()?;
                    Some(Arc::new(if settings.tray.invert_icons {
                        sized.inverted()
                    } else {
                        sized
                    }))
                }),
            };
            self.tray.of.push(icon.of);
            self.tray.made.push(Pin {
                key,
                tip: tray::said(icon),
                picture,
                whole: icon.picture.clone(),
            });
        }
        self.tray.made_for = Some(made_for);
        // Its program can end while it's dragged.
        let made = &self.tray.made;
        self.tray
            .held
            .take_if(|held| !made.iter().any(|pin| pin.key == held.key));
        let pinned = self.zones().pinned;
        let pin = |key: &String| self.tray.made.iter().find(|pin| pin.key == *key).cloned();
        let pins = Some(pinned.iter().filter_map(pin).collect());
        let other = self.state.tray != pins;
        self.state.tray = pins;
        // What isn't on the bar only shows on the flyout.
        other
            || self
                .open_flyout()
                .is_some_and(|open| open.kind == Kind::Tray)
    }

    /// As the settings have them, without what's being dragged.
    fn zones(&self) -> Zones {
        let keys: Vec<_> = self.tray.made.iter().map(|pin| pin.key.clone()).collect();
        Zones::of(&keys, &self.settings.tray)
    }

    fn tray_trouble(&self) -> Option<Trouble> {
        if self.settings.is_hidden(Item::Tray) {
            return Some(Trouble::Off);
        }
        self.tray.told.trouble
    }

    pub(super) fn tray_known(&self) -> bool {
        self.tray.known || self.tray_trouble().is_some()
    }

    pub(super) fn tray_sheet(&self) -> (Sheet, Pictures) {
        let made = &self.tray.made;
        let (mut zones, mut least) = (self.zones(), [0; 2]);
        if let Some(held) = &self.tray.held {
            zones = zones.moved(&held.key, held.pinned, held.index);
            least = held.rows;
        }
        let shown = tray::Shown {
            icons: made
                .iter()
                .map(|pin| (pin.key.clone(), pin.tip.clone(), picture_key(pin)))
                .collect(),
            zones: &zones,
            least,
            trouble: self.tray_trouble(),
        };
        let pictures = made
            .iter()
            .filter_map(|pin| Some((picture_key(pin)?, pin.picture.clone()?)));
        (
            tray::sheet(&shown, self.settings.theme.font_size),
            pictures.collect(),
        )
    }

    /// Looks whose programs are gone, when someone's about to see them.
    pub(super) fn look_at_tray(&self) {
        if let Some(Source::Real(stand)) = &self.tray.source {
            stand.look();
        }
    }

    /// An icon goes with the pointer. Only where it would go by now matters here.
    pub(super) fn carry_icon(&mut self, key: String, at: (f32, f32)) -> bool {
        let zones = self.zones();
        let Some(open) = self.open_flyout() else {
            return false;
        };
        let rem = self.settings.theme.font_size;
        let (pinned, index) = tray::place_at(open.sheet(), &zones, &key, at, rem);
        let held = self.tray.held.as_ref();
        if held.is_some_and(|held| (&held.key, held.pinned, held.index) == (&key, pinned, index)) {
            return false;
        }
        let rows = held.map_or_else(|| zones.rows(), |held| held.rows);
        self.tray.held = Some(Held {
            key,
            pinned,
            index,
            rows,
        });
        true
    }

    /// It stays where it would go, or goes back.
    pub(super) fn drop_icon(&mut self, stays: bool) {
        let Some(held) = self.tray.held.take().filter(|_| stays) else {
            return;
        };
        let zones = self.zones().moved(&held.key, held.pinned, held.index);
        self.save_zones(&zones);
    }

    pub(super) fn nudge_icon(&mut self, key: &str, way: Nudge) {
        let zones = self.zones().nudged(key, way);
        self.save_zones(&zones);
    }

    fn save_zones(&mut self, zones: &Zones) {
        if *zones == self.zones() {
            return;
        }
        let [pinned, order] = zones.saved(&self.settings.tray);
        self.set_all(vec![
            ("tray.pinned", json!(pinned)),
            ("tray.order", json!(order)),
        ]);
    }

    /// What someone did to an icon on the bar, by its place there.
    pub(super) fn click_pin(&mut self, strip: usize, at: usize, click: Click) {
        let pin = self.state.tray.as_ref().and_then(|pins| pins.get(at));
        let place = self
            .strips
            .get(strip)
            .and_then(|strip| strip.bar.pin_place(at));
        if let Some((key, place)) = pin.map(|pin| pin.key.clone()).zip(place) {
            self.click_icon(&key, click, place);
        }
    }

    pub(super) fn click_icon(&mut self, key: &str, click: Click, place: RECT) {
        let middle = (
            (place.left + place.right) / 2,
            (place.top + place.bottom) / 2,
        );
        // Where the pointer is, if it's there, or where someone sees the icon who uses the keyboard.
        let by_key = matches!(click, Click::Key | Click::Menu) || PRETENDING.get();
        let mut pointer = POINT::default();
        unsafe { _ = GetCursorPos(&mut pointer) };
        let within = |at: &POINT| {
            (place.left..place.right).contains(&at.x) && (place.top..place.bottom).contains(&at.y)
        };
        let at = if !by_key && within(&pointer) {
            (pointer.x, pointer.y)
        } else {
            middle
        };
        let icon = self.tray.made.iter().position(|pin| pin.key == key);
        let Some(of) = icon.map(|icon| self.tray.of[icon]) else {
            return;
        };
        if click != Click::Hover {
            self.tip = None;
            if self.pretend(&format!("tray {} {key} at {},{}", click.name(), at.0, at.1)) {
                return;
            }
        }
        if let Some(Source::Real(stand)) = &self.tray.source {
            stand.click(of, click, at, place);
        }
    }

    /// The same on the flyout.
    pub(super) fn click_on_sheet(&mut self, key: &str, click: Click) {
        let place = self.open_flyout().and_then(|open| open.icon_place(key));
        if let Some(place) = place {
            self.click_icon(key, click, place);
        }
    }

    /// Has what opens the flyout show whether it's open.
    pub(super) fn unfold_tray(&mut self) -> Result<()> {
        let open = self.open_flyout().filter(|open| open.kind == Kind::Tray);
        let on = open.map(|open| open.anchor.screen.name.clone());
        for strip in &mut self.strips {
            let unfolded = on.as_ref() == Some(&strip.screen.name);
            if std::mem::replace(&mut strip.here.unfolded, unfolded) != unfolded {
                strip.refresh(&self.state)?;
            }
        }
        Ok(())
    }

    /// Whether this is an icon on its way, for which nothing but the flyout has to be looked at.
    pub(super) fn is_carrying(&self, input: &Input) -> bool {
        matches!(input, Input::Move(..))
            && self
                .open_flyout()
                .is_some_and(crate::flyout::Flyout::is_carrying)
    }

    /// Looks up what only Windows knows, when the settings open: whether the tray can be stood in for, and whether Quartz
    /// starts with Windows. For tests, `QUARTZ_STARTUP` says the second.
    pub(super) fn look_at_windows(&mut self) {
        let yes = takeover::ask(cfg!(test));
        self.tray.cannot = match (stand_in_file(), yes) {
            (Some(file), _) => stand_in(&file).trouble,
            (None, Some(yes)) if self.tray.source.is_none() => quartz_platform::tray::trouble(yes),
            _ => None,
        };
        self.tray.startup_trouble = None;
        self.tray.startup = match yes {
            Some(yes) => startup::read(yes),
            None => match std::env::var("QUARTZ_STARTUP").as_deref() {
                Ok("on") => Startup::On,
                Ok("forbidden") => Startup::Forbidden,
                Ok("off") | Err(_) => Startup::Off,
                Ok(path) => Startup::Elsewhere(path.into()),
            },
        };
    }

    pub(super) fn set_startup(&mut self, on: bool) {
        if self.pretend(&format!("startup {on}")) {
            self.tray.startup = if on { Startup::On } else { Startup::Off };
            return;
        }
        let Some(yes) = takeover::ask(cfg!(test)) else {
            return;
        };
        let done = startup::turn(yes, on);
        self.tray.startup = startup::read(yes);
        self.files.log(match (&done, on) {
            (Ok(()), true) => "Quartz starts with Windows from now on",
            (Ok(()), false) => "Quartz doesn't start with Windows any more",
            (Err(_), _) => "starting with Windows couldn't be changed",
        });
        self.tray.startup_trouble = done
            .err()
            .map(|error| format!("Windows refused: {}", error.message()));
    }

    pub(super) fn windows_hints(&self) -> Vec<Hint> {
        let mut hints = Vec::new();
        let off = self.settings.is_hidden(Item::Tray);
        let trouble = if off {
            self.tray.cannot
        } else {
            self.tray.told.trouble
        };
        if let Some(trouble) = trouble {
            hints.push(Hint {
                path: "sections.tray",
                text: format!("{}.", trouble.why()),
                off,
            });
        }
        let startup = self.tray.startup_trouble.clone().map(|text| (text, false));
        if let Some((text, off)) = startup.or_else(|| self.tray.startup.about()) {
            hints.push(Hint {
                path: STARTUP,
                text,
                off,
            });
        }
        hints
    }

    /// Leaves out what the owner's own icons are called and say, as the status is read by others too.
    pub(super) fn without_names(&self, status: &mut Value) {
        if !matches!(self.tray.source, Some(Source::Real(_))) {
            return;
        }
        let on_pin = |strip: &Strip| matches!(strip.here.hover, Some(Hit::Tray(_)));
        let on_icon = self
            .open_flyout()
            .is_some_and(|open| open.kind == Kind::Tray);
        if on_icon || self.strips.iter().any(on_pin) {
            status["tip"] = Value::Null;
        }
        let number = |icons: Option<&mut Vec<Value>>| {
            for (at, icon) in icons.into_iter().flatten().enumerate() {
                icon[0] = json!(at);
            }
        };
        number(status["tray"].as_array_mut());
        for bar in status["bars"].as_array_mut().into_iter().flatten() {
            number(bar["tray"].as_array_mut());
        }
        if !on_icon {
            return;
        }
        for of in ["focus", "carried"] {
            status["flyout"][of] = Value::Null;
        }
        let parts = status["flyout"]["parts"].as_array_mut();
        for (at, part) in parts.into_iter().flatten().enumerate() {
            if part["id"]
                .as_str()
                .is_some_and(|id| id.starts_with("icon "))
            {
                *part = json!({"id": format!("icon {at}"), "place": part["place"]});
            }
        }
    }

    pub(super) fn report_tray(&self) -> Value {
        json!({
            "on": self.tray.source.is_some(),
            "real": matches!(self.tray.source, Some(Source::Real(_))),
            "icons": self.tray.made.len(),
            "trouble": self.tray_trouble().map(Trouble::why),
            "startup": self.tray.startup.is_on(),
        })
    }
}
