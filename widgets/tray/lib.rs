//! The icons of the tray: who's asked for them, what's made of them for the bar and the flyout, and what's done to them
//! there. Only the owner's own copy stands in for the real tray, and only while its section is on.

mod stand_in;
pub mod zones;

use quartz_widget::{
    Click, Done, Face, Host, Input, Mini, News, Nudge, Widget,
    flyout::{PICTURE, Sheet},
    json::{Value, json},
    private::{
        image::Picture,
        network::Watch,
        tray::{self, Owner, Stand, Told, Trouble, Yes},
    },
};
use std::{collections::HashMap, sync::Arc, time::Duration};
use windows::Win32::Foundation::RECT;
use zones::Zones;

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

/// An icon as it's shown.
#[derive(Clone)]
struct Pin {
    key: String,
    tip: String,
    /// In the size it's shown in with what that's known by, and as it came.
    picture: Option<(String, Arc<Picture>)>,
    whole: Option<Arc<Picture>>,
}

/// Its settings: the names of the icons on the bar and the order of all, and whether they're inverted.
#[derive(Clone, Default, PartialEq)]
struct Options {
    pinned: Vec<String>,
    order: Vec<String>,
    invert: bool,
}

pub struct Tray {
    host: Host,
    options: Options,
    /// The font's size, and the largest scaling of a monitor with a bar.
    rem: f32,
    scale: f32,
    /// Whether its section is on.
    on: bool,
    open: bool,
    source: Option<Source>,
    told: Told,
    /// Whether anything was told since it's on.
    known: bool,
    /// What everything was last made for, and all of it in the order it came.
    made_for: Option<(Options, u32)>,
    made: Vec<Pin>,
    of: Vec<Owner>,
    held: Option<Held>,
    /// Why it can't be turned on, as far as was seen when the settings opened.
    cannot: Option<Trouble>,
}

pub fn make(host: Host) -> Tray {
    Tray {
        host,
        options: Options::default(),
        rem: 14.0,
        scale: 1.0,
        on: false,
        open: false,
        source: None,
        told: Told::default(),
        known: false,
        made_for: None,
        made: Vec::new(),
        of: Vec::new(),
        held: None,
        cannot: None,
    }
}

impl Tray {
    /// Only for the owner's own copy.
    fn may(&self) -> Option<Yes> {
        tray::may(cfg!(test)).filter(|_| self.host.is_real())
    }

    fn start(&mut self) {
        let host = self.host.clone();
        self.source = Some(match (stand_in::file(), self.may()) {
            (Some(file), _) => {
                let mut last = None;
                let read = move || {
                    let told = stand_in::read(&file);
                    let other = last.as_ref() != Some(&told);
                    last = Some(told.clone());
                    other.then_some(told)
                };
                let send = move |told: Option<Told>| told.into_iter().for_each(|told| host.post(told));
                Source::Pretend(Watch::start(Duration::from_millis(100), read, send))
            }
            (None, Some(yes)) => {
                self.host.log("the tray is on: Quartz stands in for it");
                Source::Real(Stand::start(yes, move |told| host.post(told)))
            }
            (None, None) => {
                self.known = true;
                Source::Nobody
            }
        });
    }

    fn stop(&mut self) {
        if self.source.take().is_none() {
            return;
        }
        (self.told, self.known) = (Told::default(), false);
        (self.made_for, self.held) = (None, None);
        self.made.clear();
        self.of.clear();
        self.host.log("the tray is off");
    }

    /// Makes what's shown of what was told, if `told` or something it's made for has changed.
    fn make_icons(&mut self, told: bool) {
        let size = (PICTURE * self.rem * self.scale).round() as u32;
        if !told && self.made_for.as_ref().is_some_and(|(options, of)| (options, *of) == (&self.options, size)) {
            return;
        }
        let invert = self.options.invert;
        let same_look = self.made_for.as_ref().is_some_and(|(before, of)| (before.invert, *of) == (invert, size));
        // Those that are as they were aren't made again.
        let mut before: HashMap<Owner, Pin> = self.of.drain(..).zip(self.made.drain(..)).collect();
        let icons = &self.told.icons;
        for (icon, key) in icons.iter().zip(zones::keys(icons)) {
            let old = before.remove(&icon.of).filter(|_| same_look);
            let picture = match (&icon.picture, old) {
                (Some(whole), Some(old)) if old.whole.as_ref().is_some_and(|it| Arc::ptr_eq(it, whole)) => old.picture,
                (whole, _) => whole.as_ref().and_then(|whole| {
                    let sized = whole.sized(size).ok()?;
                    let sized = Arc::new(if invert { sized.inverted() } else { sized });
                    // Another picture has another name.
                    Some((format!("{key} {:p}", Arc::as_ptr(&sized)), sized))
                }),
            };
            self.of.push(icon.of);
            self.made.push(Pin { key, tip: zones::said(icon), picture, whole: icon.picture.clone() });
        }
        self.made_for = Some((self.options.clone(), size));
        // Its program can end while it's dragged.
        let made = &self.made;
        self.held.take_if(|held| !made.iter().any(|pin| pin.key == held.key));
    }

    /// As the settings have them, without what's being dragged.
    fn zones(&self) -> Zones {
        let keys: Vec<_> = self.made.iter().map(|pin| pin.key.clone()).collect();
        Zones::of(&keys, &self.options.pinned, &self.options.order)
    }

    fn trouble(&self) -> Option<Trouble> {
        if !self.on {
            return Some(Trouble::Off);
        }
        self.told.trouble
    }

    fn sheet_at(&self, rem: f32) -> Sheet {
        let (mut zones, mut least) = (self.zones(), [0; 2]);
        if let Some(held) = &self.held {
            zones = zones.moved(&held.key, held.pinned, held.index);
            least = held.rows;
        }
        let icon = |pin: &Pin| (pin.key.clone(), pin.tip.clone(), pin.picture.as_ref().map(|one| one.0.clone()));
        let shown = zones::Shown {
            icons: self.made.iter().map(icon).collect(),
            zones: &zones,
            least,
            trouble: self.trouble(),
        };
        zones::sheet(&self.host, &shown, rem)
    }

    /// An icon goes with the pointer. Only where it would go by now matters here.
    fn carry(&mut self, key: &str, at: (f32, f32)) -> Done {
        let zones = self.zones();
        let (pinned, index) = zones::place_at(&self.sheet_at(self.rem), &zones, key, at, self.rem);
        let held = self.held.as_ref();
        if held.is_some_and(|held| (&held.key[..], held.pinned, held.index) == (key, pinned, index)) {
            return Done::Nothing;
        }
        let rows = held.map_or_else(|| zones.rows(), |held| held.rows);
        self.held = Some(Held { key: key.into(), pinned, index, rows });
        Done::Redraw
    }

    fn save(&self, zones: &Zones) -> Done {
        if *zones == self.zones() {
            return Done::Redraw;
        }
        let [pinned, order] = zones.saved(&self.options.pinned, &self.options.order);
        Done::SetAll(vec![("pinned".into(), json!(pinned)), ("order".into(), json!(order))])
    }

    fn click(&self, key: &str, click: Click, at: (i32, i32), [left, top, right, bottom]: [i32; 4]) {
        let icon = self.made.iter().position(|pin| pin.key == key);
        let Some(of) = icon.map(|icon| self.of[icon]) else {
            return;
        };
        if click != Click::Hover && self.host.pretend(&format!("tray {} {key} at {},{}", click.name(), at.0, at.1)) {
            return;
        }
        if let Some(Source::Real(stand)) = &self.source {
            stand.click(of, click, at, RECT { left, top, right, bottom });
        }
    }
}

impl Widget for Tray {
    fn options(&mut self, options: &Value) {
        let list = |key: &str| {
            let all = options[key].as_array().into_iter().flatten();
            all.filter_map(|one| Some(one.as_str()?.to_owned())).collect()
        };
        self.options = Options {
            pinned: list("pinned"),
            order: list("order"),
            invert: options["invertIcons"] == true,
        };
    }

    fn shown_at(&mut self, rem: f32, scale: f32) {
        (self.rem, self.scale) = (rem, scale);
    }

    /// Reads along while the section is on, seen or not: whatever it doesn't hear meanwhile is lost.
    fn switched(&mut self, on: bool) {
        self.on = on;
        if !on {
            return self.stop();
        }
        if self.source.is_none() {
            self.start();
        }
        self.make_icons(false);
    }

    fn wanted(&mut self, _on_bar: bool, open: bool) {
        // Looks whose programs are gone, when someone's about to see them.
        if open
            && !self.open
            && let Some(Source::Real(stand)) = &self.source
        {
            stand.look();
        }
        self.open = open;
    }

    fn told(&mut self, news: News) {
        // It can still come after it was turned off.
        let Ok(told) = news.downcast::<Told>() else {
            return;
        };
        if self.source.is_none() {
            return;
        }
        if told.trouble != self.told.trouble
            && let Some(trouble) = told.trouble
        {
            self.host.log(&format!("the tray: {}", trouble.why()));
        }
        (self.told, self.known) = (*told, true);
        self.make_icons(true);
    }

    fn face(&self) -> Option<Face> {
        self.source.as_ref()?;
        let zones = self.zones();
        let pin = |key: &String| {
            let pin = self.made.iter().find(|pin| pin.key == *key)?;
            let picture = pin.picture.as_ref().map(|one| one.0.clone());
            Some(Mini { key: pin.key.clone(), picture })
        };
        Some(Face::Icons { icons: zones.pinned.iter().filter_map(pin).collect() })
    }

    fn pictures(&self) -> Vec<(String, Arc<Picture>)> {
        self.made.iter().filter_map(|pin| pin.picture.clone()).collect()
    }

    fn idle(&self) -> &'static str {
        "it isn't known yet"
    }

    fn ready(&self) -> bool {
        self.known || self.trouble().is_some()
    }

    fn sheet(&self, rem: f32) -> Sheet {
        self.sheet_at(rem)
    }

    fn input(&mut self, input: Input) -> Done {
        match input {
            Input::Icon { key, click, at, place } => self.click(key, click, at, place),
            Input::Carry { key, at } => return self.carry(key, at),
            // It stays where it would go, or goes back.
            Input::Drop { stays } => {
                return match self.held.take().filter(|_| stays) {
                    Some(held) => self.save(&self.zones().moved(&held.key, held.pinned, held.index)),
                    None => Done::Redraw,
                };
            }
            Input::Nudge { key, way } => return self.nudge(key, way),
            Input::Settings => {
                self.cannot = match (stand_in::file(), self.may()) {
                    (Some(file), _) => stand_in::read(&file).trouble,
                    (None, Some(yes)) if self.source.is_none() => tray::trouble(yes),
                    _ => None,
                };
            }
            _ => {}
        }
        Done::Nothing
    }

    fn hint(&self) -> Option<(String, bool)> {
        let off = !self.on;
        let trouble = if off { self.cannot } else { self.told.trouble };
        Some((format!("{}.", trouble?.why()), off))
    }

    /// The owner's own icons: what they're called and say is theirs.
    fn private_names(&self) -> bool {
        matches!(self.source, Some(Source::Real(_)))
    }

    fn status(&self) -> Value {
        json!({
            "on": self.source.is_some(),
            "real": matches!(self.source, Some(Source::Real(_))),
            "icons": self.made.len(),
            "trouble": self.trouble().map(Trouble::why),
        })
    }
}

impl Tray {
    fn nudge(&mut self, key: &str, way: Nudge) -> Done {
        self.save(&self.zones().nudged(key, way))
    }
}
