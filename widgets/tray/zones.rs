//! What icons are known by, which of them are pinned to the bar, and the flyout where they're picked and dragged.

use quartz_widget::{
    Host, Nudge,
    flyout::{Act, Ink, Look, Part, Role, Sheet},
    lay::{AROUND, Column, NEAR, PAD, SMALL, aligned, part, text},
    private::tray::{Icon, Trouble},
    Rect,
};

/// What an icon is known by: the first line of what it says, without the numbers in it, as those change with what it reports.
/// neosoft goes by the same, so its pins can come along.
fn name(tip: &str, program: &str) -> String {
    let line = tip.lines().next().unwrap_or_default();
    let line = if line.trim().is_empty() { program } else { line };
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
        keys.push(if count > 1 { format!("{name} {count}") } else { name });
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

/// How many there are beside each other, and how much room each has.
const COLUMNS: usize = 6;
const CELL: f32 = 2.5;

impl Zones {
    /// `pinned` and `order` are what was saved.
    pub fn of(keys: &[String], pinned: &[String], order: &[String]) -> Self {
        let (on, off): (Vec<_>, Vec<_>) = keys.iter().partition(|key| pinned.contains(key));
        Self {
            pinned: sorted(on.into_iter().cloned(), pinned),
            others: sorted(off.into_iter().cloned(), order),
        }
    }

    /// With one of them at this place of a zone, as counted without it.
    pub fn moved(&self, key: &str, pinned: bool, index: usize) -> Self {
        let mut to = self.clone();
        for zone in [&mut to.pinned, &mut to.others] {
            zone.retain(|other| other != key);
        }
        let zone = if pinned { &mut to.pinned } else { &mut to.others };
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

    /// What's to be saved as pinned and as the order. Icons that aren't there now keep their places.
    pub fn saved(&self, pinned: &[String], order: &[String]) -> [Vec<String>; 2] {
        let there: Vec<_> = self.pinned.iter().chain(&self.others).cloned().collect();
        let with_absent = |now: &[String], before: &[String]| {
            let absent = before.iter().filter(|key| !there.contains(key));
            now.iter().chain(absent).cloned().collect()
        };
        [with_absent(&self.pinned, pinned), with_absent(&there, order)]
    }

    /// How many rows either takes.
    pub fn rows(&self) -> [usize; 2] {
        [&self.pinned, &self.others].map(|zone| zone.len().div_ceil(COLUMNS).max(1))
    }
}

/// What's on the flyout.
pub struct Shown<'a> {
    /// The name of each icon, what it says, and what its picture is known by.
    pub icons: Vec<(String, String, Option<String>)>,
    pub zones: &'a Zones,
    /// How many rows either zone has at least, so that nothing gets smaller under an icon that's dragged.
    pub least: [usize; 2],
    pub trouble: Option<Trouble>,
}

const PINNED: &str = "pinned tile";
const OTHERS: &str = "others tile";

pub fn sheet(host: &Host, shown: &Shown, rem: f32) -> Sheet {
    if let Some(trouble) = shown.trouble {
        // In two lines, as far as the usual width has room.
        let why = trouble.why();
        let half = why.get(..36).and_then(|start| start.rfind(' '));
        let words = match half {
            Some(at) => format!("{}\n{}", &why[..at], &why[at + 1..]),
            None => why.into(),
        };
        let mut column = Column::new(rem);
        column.nothing(host.sign(), &words);
        return column.end();
    }
    let width = COLUMNS as f32 * CELL + 2.0 * (0.5 * PAD + AROUND);
    let mut column = Column::wide(rem, width);
    let zones = [
        ("Pinned to the bar", PINNED, &shown.zones.pinned, "Drag icons here to pin them"),
        ("In the tray", OTHERS, &shown.zones.others, "Nothing else is in the tray"),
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
        column.put(Part { name: empty.into(), role: Role::Text, ..part(&format!("{id} hint"), tile, look) });
        for (at, key) in keys.iter().enumerate() {
            let side = CELL * rem;
            let start = 0.5 * PAD * rem;
            let (row, across) = (at / COLUMNS, at % COLUMNS);
            let x = tile.x + start + across as f32 * side;
            let rect = Rect::new(x, tile.y + start + row as f32 * side, side, side);
            let of = shown.icons.iter().find(|(other, ..)| other == key);
            let (said, picture) = of.map_or(("", None), |(_, said, picture)| (said, picture.clone()));
            icons.push(Part {
                name: said.into(),
                role: Role::Button,
                act: Some(Act::Widget(key.clone())),
                ..part(&format!("icon {key}"), rect, Look::Icon { key: picture })
            });
        }
        column.apart();
    }
    icons.into_iter().for_each(|icon| column.put(icon));
    column.end()
}

/// Where an icon that's dragged to this place of a sheet would go: whether that's pinned, and its place there.
pub fn place_at(sheet: &Sheet, zones: &Zones, key: &str, (x, y): (f32, f32), rem: f32) -> (bool, usize) {
    let tile = |id| sheet.find(id).map_or(Rect::default(), |part| part.rect);
    let others = tile(OTHERS);
    // The heading is still a bit of the zone before it.
    let pinned = y < others.y - rem;
    let (tile, zone) = if pinned { (tile(PINNED), &zones.pinned) } else { (others, &zones.others) };
    let side = CELL * rem;
    let start = 0.5 * PAD * rem;
    let cell = |along: f32| (along / side).floor().max(0.0) as usize;
    let across = cell(x - tile.x - start).min(COLUMNS - 1);
    let count = zone.iter().filter(|other| *other != key).count();
    let index = cell(y - tile.y - start) * COLUMNS + across;
    (pinned, index.min(count))
}
