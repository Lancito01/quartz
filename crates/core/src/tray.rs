//! The icons programs have in the tray: which there are, what they're known by between two starts, which of them are pinned
//! to the bar, and the flyout where they're picked and dragged.

pub mod wire;

use crate::{
    flyout::{Act, Ink, Look, Part, Role, Sheet, Sign},
    lay::{Column, NEAR, PAD, SMALL, aligned, part, text},
    panel::Rect,
    settings::Tray as Settings,
};
use wire::{Does, Owner, Said};

/// One of them, with its picture as whoever keeps it has it.
#[derive(Clone, Debug, PartialEq)]
pub struct Icon<P> {
    pub of: Owner,
    pub window: u32,
    pub id: u32,
    pub tip: String,
    /// The name of its program, for one that says nothing.
    pub program: String,
    pub picture: Option<P>,
    pub callback: Option<u32>,
    pub version: u32,
    pub hidden: bool,
}

/// All that programs have told, in the order they came.
#[derive(Clone, Debug)]
pub struct Icons<P>(pub Vec<Icon<P>>);

impl<P> Default for Icons<P> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<P: Clone + PartialEq> Icons<P> {
    /// Takes in what the real tray has agreed to. `picture` turns the handle in it into a picture, and `program` names the one
    /// a window is of. Whether anything shows differently now.
    pub fn take(
        &mut self,
        said: &Said,
        picture: impl FnOnce(u32) -> Option<P>,
        program: impl FnOnce(u32) -> String,
    ) -> bool {
        let of = said.owner();
        let at = self.0.iter().position(|icon| icon.of == of);
        match (said.does, at) {
            (Does::Remove, Some(at)) => {
                return !self.0.remove(at).hidden;
            }
            (Does::Add | Does::Change, _) => {}
            (Does::Version, Some(at)) => {
                self.0[at].version = said.version;
                return false;
            }
            _ => return false,
        }
        // One that's changed may be from before anyone listened.
        let at = at.unwrap_or_else(|| {
            self.0.push(Icon {
                of,
                window: said.window,
                id: said.id,
                tip: String::new(),
                program: program(said.window),
                picture: None,
                callback: None,
                version: 0,
                hidden: false,
            });
            self.0.len() - 1
        });
        let icon = &mut self.0[at];
        let before = icon.clone();
        if said.does == Does::Add {
            // Its program has started again and is another window now, or says it once more.
            (icon.window, icon.id) = (said.window, said.id);
        }
        icon.callback = said.callback.or(icon.callback);
        icon.hidden = said.hidden.unwrap_or(icon.hidden);
        if let Some(tip) = &said.tip {
            icon.tip = tip.trim().to_owned();
        }
        if let Some(handle) = said.picture {
            // One that can't be read stays as it was, as it's most likely about to change again.
            let new = if handle == 0 {
                None
            } else {
                picture(handle).or(icon.picture.take())
            };
            icon.picture = new;
        }
        let seen = |icon: &Icon<P>| {
            let all = (icon.window, icon.tip.clone(), icon.picture.clone());
            (!icon.hidden).then_some(all)
        };
        seen(&before) != seen(icon)
    }

    /// Without those whose window is gone. Whether there were any.
    pub fn sweep(&mut self, is_there: impl Fn(u32) -> bool) -> bool {
        let count = self.0.len();
        self.0.retain(|icon| is_there(icon.window));
        self.0.len() != count
    }

    /// Those that show.
    pub fn seen(&self) -> Vec<Icon<P>> {
        let seen = self.0.iter().filter(|icon| !icon.hidden);
        seen.cloned().collect()
    }
}

/// What an icon is known by: the first line of what it says, without the numbers in it, as those change with what it reports.
/// neosoft goes by the same, so its pins can come along.
fn name(tip: &str, program: &str) -> String {
    let line = tip.lines().next().unwrap_or_default();
    let line = if line.trim().is_empty() {
        program
    } else {
        line
    };
    let is_number = |c: char| c.is_ascii_digit() || "%.,:".contains(c);
    let words = line.replace(is_number, " ").to_lowercase();
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The names of all of them, in the order they came. The second of the same name is `name 2`.
pub fn keys<P>(icons: &[Icon<P>]) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    let mut keys = Vec::new();
    for icon in icons {
        let name = name(&icon.tip, &icon.program);
        seen.push(name.clone());
        let count = seen.iter().filter(|other| **other == name).count();
        keys.push(if count > 1 {
            format!("{name} {count}")
        } else {
            name
        });
    }
    keys
}

/// What a screen reader and the tip say.
pub fn said<P>(icon: &Icon<P>) -> String {
    match (icon.tip.is_empty(), icon.program.is_empty()) {
        (false, _) => icon.tip.clone(),
        (true, false) => icon.program.clone(),
        (true, true) => "An icon without a name".into(),
    }
}

/// Which icons are on the bar and which aren't, by their names.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Zones {
    pub pinned: Vec<String>,
    pub others: Vec<String>,
}

/// In the order of a list, with those that aren't in it at the end.
fn sorted(keys: impl Iterator<Item = String>, by: &[String]) -> Vec<String> {
    let mut keys: Vec<_> = keys.collect();
    let rank = |key: &String| by.iter().position(|other| other == key).unwrap_or(by.len());
    keys.sort_by_key(rank);
    keys
}

impl Zones {
    pub fn of(keys: &[String], settings: &Settings) -> Self {
        let is_pinned = |key: &&String| settings.pinned.contains(key);
        let (pinned, others): (Vec<_>, Vec<_>) = keys.iter().partition(is_pinned);
        Self {
            pinned: sorted(pinned.into_iter().cloned(), &settings.pinned),
            others: sorted(others.into_iter().cloned(), &settings.order),
        }
    }

    /// With one of them at this place of a zone, as counted without it.
    pub fn moved(&self, key: &str, pinned: bool, index: usize) -> Self {
        let mut to = self.clone();
        for zone in [&mut to.pinned, &mut to.others] {
            zone.retain(|other| other != key);
        }
        let zone = if pinned {
            &mut to.pinned
        } else {
            &mut to.others
        };
        zone.insert(index.min(zone.len()), key.into());
        to
    }

    /// With one of them a place further on or back in its zone, or in the other zone. By keys.
    pub fn nudged(&self, key: &str, way: Nudge) -> Self {
        let find = |zone: &[String]| zone.iter().position(|other| other == key);
        let (pinned, at) = match (find(&self.pinned), find(&self.others)) {
            (Some(at), _) => (true, at),
            (_, Some(at)) => (false, at),
            _ => return self.clone(),
        };
        match way {
            Nudge::On => self.moved(key, pinned, at + 1),
            Nudge::Back => self.moved(key, pinned, at.saturating_sub(1)),
            Nudge::Pin if !pinned => self.moved(key, true, usize::MAX),
            Nudge::Unpin if pinned => self.moved(key, false, 0),
            _ => self.clone(),
        }
    }

    /// `tray.pinned` and `tray.order` for this. Icons that aren't there now keep their places.
    pub fn saved(&self, settings: &Settings) -> [Vec<String>; 2] {
        let there: Vec<_> = self.pinned.iter().chain(&self.others).cloned().collect();
        let with_absent = |now: &[String], before: &[String]| {
            let absent = before.iter().filter(|key| !there.contains(key));
            now.iter().chain(absent).cloned().collect()
        };
        [
            with_absent(&self.pinned, &settings.pinned),
            with_absent(&there, &settings.order),
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nudge {
    On,
    Back,
    Pin,
    Unpin,
}

/// Why there's nothing to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Another program stands in for the tray already.
    Taken,
    /// It would let programs without rights reach one that has them.
    Elevated,
    /// Explorer isn't running, or has no taskbar.
    NoTaskbar,
    Failed,
    /// Its section is.
    Off,
}

impl Trouble {
    pub fn why(self) -> &'static str {
        match self {
            Self::Taken => "Another program shows the tray already, such as Zebar",
            Self::Elevated => "Not while Quartz runs as administrator",
            Self::NoTaskbar => "Explorer's taskbar isn't there",
            Self::Off => "The tray is off. It's turned on in the settings",
            Self::Failed => "Windows didn't allow it. The log says more",
        }
    }
}

/// How many there are beside each other, how much room each has, and how wide its picture is.
const COLUMNS: usize = 6;
const CELL: f32 = 2.5;
pub const PICTURE: f32 = 1.25;

/// What's on the flyout.
pub struct Shown<'a> {
    /// The name of each icon, what it says, and what its picture is known by.
    pub icons: Vec<(String, String, Option<String>)>,
    pub zones: &'a Zones,
    /// How many rows either zone has at least, so that nothing gets smaller under an icon that's dragged.
    pub least: [usize; 2],
    pub trouble: Option<Trouble>,
}

impl Zones {
    /// How many rows either takes.
    pub fn rows(&self) -> [usize; 2] {
        [&self.pinned, &self.others].map(|zone| zone.len().div_ceil(COLUMNS).max(1))
    }
}

/// The part of an icon.
pub fn part_of(key: &str) -> String {
    format!("icon {key}")
}

const PINNED: &str = "pinned tile";
const OTHERS: &str = "others tile";

pub fn sheet(shown: &Shown, rem: f32) -> Sheet {
    if let Some(trouble) = shown.trouble {
        // In two lines, as far as the usual width has room.
        let why = trouble.why();
        let half = why.get(..36).and_then(|start| start.rfind(' '));
        let words = match half {
            Some(at) => format!("{}\n{}", &why[..at], &why[at + 1..]),
            None => why.into(),
        };
        let mut column = Column::new(rem);
        column.nothing(Sign::Tray, &words);
        return column.end();
    }
    let width = COLUMNS as f32 * CELL + 2.0 * (0.5 * PAD + crate::lay::AROUND);
    let mut column = Column::wide(rem, width);
    let zones = [
        (
            "Pinned to the bar",
            PINNED,
            &shown.zones.pinned,
            "Drag icons here to pin them",
        ),
        (
            "In the tray",
            OTHERS,
            &shown.zones.others,
            "Nothing else is in the tray",
        ),
    ];
    let [first, second] = shown.zones.rows();
    let rows = [first.max(shown.least[0]), second.max(shown.least[1])];
    // Icons are over all tiles, as one of them can be on its way from one to the other.
    let mut icons = Vec::new();
    for ((title, id, keys, empty), rows) in zones.into_iter().zip(rows) {
        column.heading(title);
        let tile = column.tile((rows as f32 * CELL + PAD) * rem, NEAR);
        column.put(part(id, tile, Look::Tile { lit: false }));
        // It's always there, as the others would be made again for one that comes or goes.
        let empty = if keys.is_empty() { empty } else { "" };
        let look = aligned(text(empty, SMALL * rem, Ink::Quiet), false, 0.5);
        column.put(Part {
            name: empty.into(),
            role: Role::Text,
            ..part(&format!("{id} hint"), tile, look)
        });
        for (at, key) in keys.iter().enumerate() {
            let side = CELL * rem;
            let start = 0.5 * PAD * rem;
            let (row, across) = (at / COLUMNS, at % COLUMNS);
            let x = tile.x + start + across as f32 * side;
            let rect = Rect::new(x, tile.y + start + row as f32 * side, side, side);
            let of = shown.icons.iter().find(|(other, ..)| other == key);
            let (said, picture) =
                of.map_or(("", None), |(_, said, picture)| (said, picture.clone()));
            icons.push(Part {
                name: said.into(),
                role: Role::Button,
                act: Some(Act::Tray(key.clone())),
                ..part(&part_of(key), rect, Look::Icon { key: picture })
            });
        }
        column.apart();
    }
    icons.into_iter().for_each(|icon| column.put(icon));
    column.end()
}

/// Where an icon that's dragged to this place of a sheet would go: whether that's pinned, and its place there.
pub fn place_at(
    sheet: &Sheet,
    zones: &Zones,
    key: &str,
    (x, y): (f32, f32),
    rem: f32,
) -> (bool, usize) {
    let tile = |id| sheet.find(id).map_or(Rect::default(), |part| part.rect);
    let others = tile(OTHERS);
    // The heading is still a bit of the zone before it.
    let pinned = y < others.y - rem;
    let (tile, zone) = if pinned {
        (tile(PINNED), &zones.pinned)
    } else {
        (others, &zones.others)
    };
    let side = CELL * rem;
    let start = 0.5 * PAD * rem;
    let cell = |along: f32| (along / side).floor().max(0.0) as usize;
    let across = cell(x - tile.x - start).min(COLUMNS - 1);
    let count = zone.iter().filter(|other| *other != key).count();
    let index = cell(y - tile.y - start) * COLUMNS + across;
    (pinned, index.min(count))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(does: Does, id: u32) -> Said {
        Said {
            does,
            window: 100 + id,
            id,
            named: None,
            callback: None,
            picture: None,
            tip: None,
            hidden: None,
            version: 0,
        }
    }

    fn tips(icons: &Icons<u32>) -> Vec<String> {
        icons.seen().into_iter().map(|icon| icon.tip).collect()
    }

    fn take(icons: &mut Icons<u32>, said: Said) -> bool {
        icons.take(
            &said,
            |handle| (handle != 13).then_some(handle),
            |_| "app".into(),
        )
    }

    #[test]
    fn icons_come_change_hide_and_go() {
        let mut icons = Icons::default();
        let with = |does, id, tip: &str, picture| Said {
            tip: Some(tip.into()),
            picture: Some(picture),
            callback: Some(0x8000),
            ..said(does, id)
        };
        assert!(take(&mut icons, with(Does::Add, 1, "One", 1)));
        assert!(
            take(&mut icons, with(Does::Change, 2, "Two", 2)),
            "it was there before us"
        );
        assert_eq!(tips(&icons), ["One", "Two"]);
        // The same again is nothing new, and only what's said changes.
        assert!(!take(&mut icons, with(Does::Add, 1, "One", 1)));
        let picture = |id, picture| Said {
            picture: Some(picture),
            ..said(Does::Change, id)
        };
        assert!(take(&mut icons, picture(1, 5)) && !take(&mut icons, picture(1, 5)));
        assert!(
            !take(&mut icons, picture(1, 13)),
            "a picture that can't be read"
        );
        assert_eq!((icons.0[0].picture, &*icons.0[0].tip), (Some(5), "One"));
        assert!(take(&mut icons, picture(1, 0)) && icons.0[0].picture.is_none());
        assert!(!take(
            &mut icons,
            Said {
                version: 4,
                ..said(Does::Version, 1)
            }
        ));
        assert_eq!((icons.0[0].version, icons.0[0].callback), (4, Some(0x8000)));

        let hidden = |on| Said {
            hidden: Some(on),
            ..said(Does::Change, 1)
        };
        assert!(take(&mut icons, hidden(true)) && tips(&icons) == ["Two"]);
        assert!(!take(&mut icons, picture(1, 8)), "nobody sees it");
        assert!(take(&mut icons, hidden(false)) && tips(&icons) == ["One", "Two"]);

        assert!(
            !take(&mut icons, said(Does::Focus, 1)) && !take(&mut icons, said(Does::Remove, 9))
        );
        assert!(take(&mut icons, said(Does::Remove, 1)) && tips(&icons) == ["Two"]);
        assert!(!icons.sweep(|window| window == 102) && icons.sweep(|_| false));
        assert!(icons.0.is_empty());
    }

    #[test]
    fn one_with_a_name_of_its_own_stays_itself_when_its_program_starts_again() {
        let mut icons = Icons::default();
        let named = |window| Said {
            window,
            named: Some([1; 16]),
            tip: Some("Named".into()),
            ..said(Does::Add, 1)
        };
        assert!(take(&mut icons, named(1)) && take(&mut icons, named(2)));
        assert_eq!((icons.0.len(), icons.0[0].window), (1, 2));
    }

    fn some(tips: &[&str]) -> Vec<Icon<u32>> {
        let mut icons = Icons::default();
        for (id, tip) in tips.iter().enumerate() {
            let tip = Some((*tip).to_owned());
            take(
                &mut icons,
                Said {
                    tip,
                    ..said(Does::Add, id as u32)
                },
            );
        }
        icons.0
    }

    #[test]
    fn they_are_known_by_what_does_not_change() {
        let icons = some(&["Battery: 72%", "Mail\n3 new", "", "Mail - 12", "Mail", ""]);
        assert_eq!(
            keys(&icons),
            ["battery", "mail", "app", "mail -", "mail 2", "app 2"]
        );
        assert_eq!(
            (super::said(&icons[1]), super::said(&icons[2])),
            ("Mail\n3 new".into(), "app".into())
        );
    }

    fn settings(pinned: &[&str], order: &[&str]) -> Settings {
        let own = |all: &[&str]| all.iter().map(|one| (*one).to_owned()).collect();
        Settings {
            pinned: own(pinned),
            order: own(order),
            invert_icons: false,
        }
    }

    #[test]
    fn pins_and_the_order_stay_also_of_those_that_are_not_there() {
        let keys: Vec<_> = ["a", "b", "c", "d"].map(str::to_owned).into();
        let settings = settings(&["d", "gone", "b"], &["x", "c"]);
        let zones = Zones::of(&keys, &settings);
        assert_eq!(
            (zones.pinned.clone(), zones.others.clone()),
            (vec!["d".into(), "b".into()], vec!["c".into(), "a".into()])
        );
        let to = zones.moved("a", true, 1);
        assert_eq!(to.pinned, ["d", "a", "b"]);
        let [pinned, order] = to.saved(&settings);
        assert_eq!(pinned, ["d", "a", "b", "gone"]);
        assert_eq!(order, ["d", "a", "b", "c", "x"]);
        // Nothing moved, nothing lost.
        assert_eq!(zones.saved(&settings)[0], ["d", "b", "gone"]);
        assert_eq!(zones.moved("d", true, 99).pinned, ["b", "d"]);

        assert_eq!(zones.nudged("d", Nudge::On).pinned, ["b", "d"]);
        assert_eq!(zones.nudged("d", Nudge::Back), zones);
        assert_eq!(zones.nudged("c", Nudge::Pin).pinned, ["d", "b", "c"]);
        assert_eq!(zones.nudged("c", Nudge::Unpin), zones);
        assert_eq!(zones.nudged("b", Nudge::Unpin).others, ["b", "c", "a"]);
        assert_eq!(zones.nudged("nobody", Nudge::Pin), zones);
    }

    fn shown(count: usize, pinned: usize) -> (Zones, Vec<(String, String, Option<String>)>) {
        let keys: Vec<_> = (0..count).map(|n| format!("icon{n}")).collect();
        let icons = keys
            .iter()
            .map(|key| (key.clone(), key.to_uppercase(), Some(key.clone())));
        let zones = Zones {
            pinned: keys[..pinned].to_vec(),
            others: keys[pinned..].to_vec(),
        };
        (zones, icons.collect())
    }

    #[test]
    fn every_icon_is_dropped_where_it_shows() {
        const REM: f32 = 14.0;
        let (zones, icons) = shown(40, 3);
        let shown = |least| Shown {
            icons: icons.clone(),
            zones: &zones,
            least,
            trouble: None,
        };
        let sheet = sheet(&shown([0; 2]), REM);
        let all: Vec<_> = sheet
            .parts
            .iter()
            .filter(|part| part.act.is_some())
            .collect();
        assert_eq!(all.len(), 40);
        for (at, part) in all.iter().enumerate() {
            let rect = part.rect;
            assert!(rect.x >= 0.0 && rect.end() <= sheet.width && rect.bottom() <= sheet.height);
            let apart = all[..at].iter().all(|other| {
                rect.x >= other.rect.end() - 0.01
                    || other.rect.x >= rect.end() - 0.01
                    || rect.y >= other.rect.bottom() - 0.01
                    || other.rect.y >= rect.bottom() - 0.01
            });
            assert!(apart, "{}", part.id);
            // Let go over its own place, nothing changes.
            let middle = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
            let Some(Act::Tray(key)) = &part.act else {
                panic!("{part:?}")
            };
            let (pinned, index) = place_at(&sheet, &zones, key, middle, REM);
            assert_eq!(zones.moved(key, pinned, index), zones, "{key}");
        }
        let to = |x, y| place_at(&sheet, &zones, "icon20", (x, y), REM);
        assert_eq!(to(-50.0, -50.0), (true, 0));
        assert_eq!(to(900.0, 0.0), (true, 3));
        assert_eq!(to(900.0, 9000.0), (false, 36));

        assert_eq!(super::sheet(&shown(zones.rows()), REM), sheet);
        assert!(super::sheet(&shown([2, 0]), REM).height > sheet.height);
    }

    #[test]
    fn an_empty_zone_and_trouble_say_so() {
        let (zones, icons) = shown(0, 0);
        let sheet = |trouble| {
            let shown = Shown {
                icons: icons.clone(),
                zones: &zones,
                least: [0; 2],
                trouble,
            };
            super::sheet(&shown, 14.0)
        };
        let says =
            |sheet: &Sheet, words: &str| sheet.parts.iter().any(|part| part.name.contains(words));
        assert!(says(&sheet(None), "Drag icons here") && says(&sheet(None), "Nothing else"));
        assert!(says(&sheet(Some(Trouble::Taken)), "Another program"));
    }
}
