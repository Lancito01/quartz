//! Where everything in the settings window goes, in pixels at 100% scaling.

use crate::arrangement::Side;
use crate::form::{self, Control, Group, Lines, Row, UPDATE, pages};
use crate::hidden::{everywhere, seen, seen_sides};
use crate::settings::{Arrangement, Item, Settings};

#[derive(Clone, Copy, Debug, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn end(self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(self) -> f32 {
        self.y + self.height
    }

    pub fn contains(self, x: f32, y: f32) -> bool {
        (self.x..self.end()).contains(&x) && (self.y..self.bottom()).contains(&y)
    }
}

/// Something to click. Rows count from the start of the page, with hidden ones left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Close,
    Page(usize),
    Row(usize),
    Option(usize, usize),
}

pub const WIDTH: f32 = 660.0;
pub const HEIGHT: f32 = 680.0;
/// The dock with the tabs and the close button, which don't scroll.
pub const HEADER: f32 = 62.0;
/// How far the dock hangs down.
pub const DOCK: f32 = 48.0;
pub const TAB_ICON: f32 = 18.0;
pub const TAB_PAD: f32 = 10.0;
/// Between a tab's icon and its name.
pub const TAB_GAP: f32 = 7.0;
pub const TEXT: f32 = 14.0;
pub const SMALL: f32 = 12.0;
/// Where a key is written, and the button beside it that takes it away.
pub const KEY: f32 = 190.0;
pub const KEY_CLEAR: f32 = 28.0;
/// How far options keep from the edge of their groove.
pub const INSET: f32 = 3.0;
pub const COLUMNS: usize = 3;
/// How tall the picture of the bar is, with a line of help over it.
pub const MAP: f32 = 106.0;
/// The size of a part on it, unless there are too many groups for that.
pub const PART: f32 = 32.0;

/// How tall a hidden part is, and what's said when there are none.
pub const HIDDEN: f32 = 36.0;

/// How tall the field a colour is picked on is, and a line of text that's only read.
pub const FIELD: f32 = 150.0;
pub const LINE: f32 = 20.0;

const SIDE: f32 = 26.0;
/// Around the rows of a well, and in them.
const WELL: f32 = 6.0;
const PAD: f32 = 10.0;
const GROOVE: f32 = 34.0;

pub struct RowPlace {
    pub row: &'static Row,
    /// All of it, which a switch takes clicks on.
    pub whole: Rect,
    pub label: Option<(f32, f32)>,
    pub note: Option<(f32, f32)>,
    /// All of its control: a groove, a rail, a switch, a button, the tiles, or the map.
    pub control: Rect,
    pub options: Vec<Rect>,
    /// Where the value of a number is written, ending here.
    pub value_end: f32,
}

impl RowPlace {
    /// Whether there's nothing to do with it.
    pub fn is_read(&self) -> bool {
        let none = self.row.control == Control::Hidden && self.options.is_empty();
        none || matches!(self.row.control, Control::Lines(_))
    }
}

#[derive(Default)]
pub struct Layout {
    pub dock: Rect,
    /// The one of the page has room for its name, and the others only have an icon.
    pub tabs: Vec<Rect>,
    /// Where the icon of each starts.
    pub icons: Vec<f32>,
    pub close: Rect,
    pub titles: Vec<(&'static str, f32, f32)>,
    pub wells: Vec<Rect>,
    pub rows: Vec<RowPlace>,
    /// Of the page, without the header.
    pub height: f32,
}

/// `measure` gives the width of a text of a size. `options` gives the names of a control's options. `picked` is the part of
/// the bar whose settings show under the map.
pub fn layout(
    page: usize,
    picked: Item,
    settings: &Settings,
    measure: &dyn Fn(&str, f32, bool) -> f32,
    options: &dyn Fn(&Control) -> Vec<String>,
) -> Layout {
    const BETWEEN: f32 = 3.0;
    const AROUND: f32 = 7.0;
    let mut all = Layout {
        close: Rect::new(WIDTH - 9.0 - 34.0, 7.0, 34.0, 34.0),
        ..Layout::default()
    };
    // As wide as the longest name needs, so that the dock stays the same.
    let named = |label: &str| TAB_ICON + TAB_GAP + measure(label, TEXT, true).ceil();
    let widest = pages()
        .iter()
        .map(|page| named(page.label))
        .fold(0.0, f32::max)
        + 2.0 * TAB_PAD;
    let small = TAB_ICON + 2.0 * TAB_PAD;
    let others = (pages().len() - 1) as f32;
    let width = widest + others * (small + BETWEEN) + 2.0 * AROUND;
    all.dock = Rect::new(((WIDTH - width) / 2.0).round(), 0.0, width, DOCK);
    let mut x = all.dock.x + AROUND;
    for (index, tab) in pages().iter().enumerate() {
        let width = if index == page { widest } else { small };
        all.tabs.push(Rect::new(x, 6.0, width, 36.0));
        all.icons.push(if index == page {
            (x + (width - named(tab.label)) / 2.0).round()
        } else {
            x + TAB_PAD
        });
        x += width + BETWEEN;
    }

    let mut y = 2.0;
    let groups = std::iter::once(&UPDATE).chain(pages()[page].groups);
    for Group { title, item, rows } in groups {
        let has = |control: Control| !options(&control).is_empty();
        let is_there = |row: &&Row| {
            row.is_shown(settings)
                && (row.control != Control::Own || has(Control::Own))
                && match row.path.split('.').next() {
                    Some("colour") => has(Control::Field),
                    Some("import") => has(Control::Lines(Lines::Import)),
                    Some("update") => has(Control::Lines(Lines::Update)),
                    Some("mistakes") => has(Control::Lines(Lines::Mistakes)),
                    _ => true,
                }
        };
        let rows: Vec<_> = rows.iter().filter(is_there).collect();
        if rows.is_empty() || item.is_some_and(|item| item != picked) {
            continue;
        }
        if let [row] = rows[..]
            && row.control == Control::Map
        {
            let whole = Rect::new(SIDE, y, WIDTH - 2.0 * SIDE, MAP);
            // The parts first, as they're on the groups.
            let map = map(&settings.arrangement, &settings.hidden(), whole);
            let options = [map.parts, map.groups].concat();
            all.rows.push(RowPlace {
                row,
                whole,
                label: None,
                note: None,
                control: whole,
                options,
                value_end: 0.0,
            });
            y += MAP + 18.0;
            continue;
        }
        // A notice has none.
        if title.is_empty() {
            y += 8.0;
        } else {
            all.titles.push((title, SIDE + WELL + PAD, y));
            y += 27.0;
        }
        let start = y;
        y += WELL;
        for row in rows {
            let set = row.control.is_field() && form::value(settings, row.path) != "";
            let place = place(row, set, y, measure, options);
            y = place.1;
            all.rows.push(place.0);
        }
        y += WELL;
        all.wells
            .push(Rect::new(SIDE, start, WIDTH - 2.0 * SIDE, y - start));
        y += 18.0;
    }
    all.height = y;
    all
}

/// How tall a group is on the picture of the bar. A line under its parts shows that it can be dragged.
pub const GROUP: f32 = PART + 18.0;

/// Where everything on the picture of the bar goes.
pub struct MapPlaces {
    /// From the left, placed as on the bar.
    pub groups: Vec<Rect>,
    /// In the order they're arranged in.
    pub parts: Vec<Rect>,
    /// Where the first group of a side would go, for sides that have none.
    pub empty: [Option<Rect>; 3],
}

/// `hidden` are parts that aren't on it.
pub fn map(arrangement: &Arrangement, hidden: &[Item], wall: Rect) -> MapPlaces {
    const SIDES: f32 = 12.0;
    let sides = seen_sides(arrangement, hidden);
    let count: usize = sides.iter().map(Vec::len).sum();
    let (around, between, least) = match count {
        ..=4 => (6.0, 12.0, 14.0),
        5..=10 => (4.0, 8.0, 8.0),
        _ => (3.0, 7.0, 5.0),
    };
    // Everything has to fit wherever the parts and groups are, so that nothing changes its size while a group is dragged, or
    // as parts are hidden and shown. That's with all of them at one side, and room for a first group at the other two.
    let most = count as f32 + 2.0;
    let free = wall.width - 2.0 * SIDES - most * 2.0 * around - (most - 1.0) * between;
    let parts = Item::all().len() as f32;
    let part = ((free - 2.0 * least) / parts).floor().min(PART);
    let empty = ((free - parts * part) / 2.0).clamp(least, PART);
    let wide = |items: &Vec<Item>| items.len() as f32 * part + 2.0 * around;
    let empty = empty + 2.0 * around;
    let long = |side: usize| {
        let there = &sides[side];
        let gaps = there.len().saturating_sub(1) as f32 * between;
        if there.is_empty() {
            empty
        } else {
            there.iter().map(wide).sum::<f32>() + gaps
        }
    };
    let (from, to) = (wall.x + SIDES, wall.end() - SIDES);
    let low = from + long(0) + between;
    let high = to - long(2) - between - long(1);
    let middle = wall.x + (wall.width - long(1)) / 2.0;
    let starts = [from, middle.min(high).max(low), to - long(2)];

    let y = wall.bottom() - GROUP - 12.0;
    let mut places = MapPlaces {
        groups: Vec::new(),
        parts: Vec::new(),
        empty: [None; 3],
    };
    for (side, some) in sides.iter().enumerate() {
        let mut x = starts[side].round();
        if some.is_empty() {
            places.empty[side] = Some(Rect::new(x, y, empty, GROUP));
        }
        for items in some {
            let rect = Rect::new(x, y, wide(items), GROUP);
            // Parts keep their size, and stand closer together.
            let first = x + around - (PART - part) / 2.0;
            let place = |i| Rect::new(first + i as f32 * part, y + 5.0, PART, PART);
            places.parts.extend((0..items.len()).map(place));
            x = rect.end() + between;
            places.groups.push(rect);
        }
    }
    places
}

/// How far in from its place the circle of a part is drawn and lit: on a crowded map they stand closer together than a
/// place is wide, and two circles next to each other would overlap.
pub fn inset(parts: &[Rect]) -> f32 {
    let steps = parts
        .windows(2)
        .map(|two| two[1].x - two[0].x)
        .filter(|step| *step > 0.0);
    let step = steps.fold(f32::MAX, f32::min);
    ((PART - step + 1.0) / 2.0).clamp(0.0, PART / 2.0)
}

/// What can be dragged on the picture of the bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Held {
    Part(Item),
    /// Two that are one piece, in their order.
    Pair([Item; 2]),
    /// By its number from the left.
    Group(usize),
}

/// Where what's held can be dropped, from the left. It's worked out once as it's taken: the places stay where they are for
/// the pointer while the bar on the picture makes room, and a move costs next to nothing.
pub struct Drops {
    all: Vec<(Arrangement, Held)>,
    /// Where each one's stretch of the picture ends, but for the last.
    ends: Vec<f32>,
    /// The first group of a side that has none is always where it's seen, however crowded it is around it.
    empty: Vec<(Rect, usize)>,
}

impl Drops {
    /// `hidden` are the other parts that aren't seen, which keep their places, and nothing goes between two `joined` ones.
    pub fn new(
        arrangement: &Arrangement,
        hidden: &[Item],
        held: Held,
        joined: Option<[Item; 2]>,
        wall: Rect,
    ) -> Self {
        let given = arrangement;
        let arrangement =
            &joined.map_or_else(|| arrangement.clone(), |pair| arrangement.glued(pair));
        let groups = arrangement.groups();
        let (item, there) = match held {
            Held::Part(item) => (item, everywhere(arrangement, hidden, item, joined)),
            Held::Pair(pair) => (
                pair[0],
                everywhere(arrangement, hidden, pair[0], Some(pair)),
            ),
            Held::Group(number) => {
                let item = seen(arrangement, hidden)[number][0];
                let from = groups.iter().position(|group| group.contains(&item));
                let from = from.unwrap_or_default();
                let mut all = Vec::new();
                for side in Side::ALL {
                    let own = usize::from(arrangement.at(side).contains(&from));
                    let places = 0..=arrangement.count(side) - own;
                    all.extend(places.map(|index| arrangement.group_moved(from, side, index)));
                }
                (item, all)
            }
        };
        // Of those that look the same, as what's between them is hidden, the one that changes nothing or the first.
        let mut all: Vec<([Vec<Vec<Item>>; 3], Arrangement)> = Vec::new();
        let mut start = 0;
        for one in there {
            let look = seen_sides(&one, hidden);
            let same = one.is_like(arrangement);
            if all.last().is_none_or(|(last, _)| *last != look) {
                all.push((look, one));
            }
            if same {
                start = all.len() - 1;
                all[start].1 = given.clone();
            }
        }
        // The middle of each, and how much room it should have.
        let mut middles: Vec<(f32, f32)> = Vec::new();
        let mut empty = Vec::new();
        for (side, rect) in map(arrangement, hidden, wall).empty.iter().enumerate() {
            let there = |(look, _): &([Vec<Vec<Item>>; 3], _)| {
                look[side].iter().any(|group| group.contains(&item))
            };
            // A group can be so wide that its own middle is far from there, and a part has others beside it.
            let part = !matches!(held, Held::Group(_));
            let rect = rect.map(|rect| {
                let less = if part { rect.width * 0.35 } else { 0.0 };
                Rect::new(rect.x + less, rect.y, rect.width - 2.0 * less, rect.height)
            });
            empty.extend(rect.zip(all.iter().position(there)));
        }
        let all: Vec<_> = match held {
            Held::Part(_) | Held::Pair(_) => {
                let items = match held {
                    Held::Pair(pair) => pair.to_vec(),
                    _ => vec![item],
                };
                let from = Picture::new(arrangement, hidden, items, wall);
                middles.extend(all.iter().map(|(look, _)| from.place(look)));
                middles[start].0 = from.from.unwrap_or(middles[start].0);
                all.into_iter().map(|(_, there)| (there, held)).collect()
            }
            Held::Group(_) => {
                let all = all.into_iter().map(|(look, there)| {
                    let mut groups = look.iter().flatten();
                    let number = groups.position(|group| group.contains(&item));
                    let number = number.unwrap_or_default();
                    let rect = map(&there, hidden, wall).groups[number];
                    middles.push((rect.x + rect.width / 2.0, 24.0));
                    (there, Held::Group(number))
                });
                all.collect()
            }
        };
        // Where it is now stays its own, and the others give way from there.
        let here = middles[start];
        let back: Vec<_> = middles[..start].iter().rev().copied().collect();
        let back = back.into_iter().map(|(x, room)| (here.0 - x, room));
        let back = spread(here.1, back.collect(), here.0 - wall.x);
        let on = middles[start + 1..].iter();
        let on = on.map(|(x, room)| (x - here.0, *room));
        let on = spread(here.1, on.collect(), wall.end() - here.0);
        let ends = (back.iter().rev().map(|by| here.0 - by))
            .chain(on.iter().map(|by| here.0 + by))
            .collect();
        Self { all, ends, empty }
    }

    /// The number of the place for something with its middle here.
    pub fn at(&self, x: f32) -> usize {
        let over = |(rect, _): &&(Rect, usize)| (rect.x..rect.end()).contains(&x);
        match self.empty.iter().find(over) {
            Some((_, first)) => *first,
            None => self.ends.partition_point(|end| *end <= x),
        }
    }

    /// The bar with it there, and what it is then.
    pub fn get(&self, number: usize) -> &(Arrangement, Held) {
        &self.all[number]
    }
}

/// The picture as it is when a part is taken, which is what someone aims at.
struct Picture {
    /// Of each side, without what's held: the groups, and the parts on them with their middles.
    sides: [Vec<(Rect, Vec<(Item, f32)>)>; 3],
    empty: [Option<Rect>; 3],
    /// What's held, and the middle of where it was, if it was seen.
    items: Vec<Item>,
    from: Option<f32>,
}

impl Picture {
    fn new(arrangement: &Arrangement, hidden: &[Item], held: Vec<Item>, wall: Rect) -> Self {
        let places = map(arrangement, hidden, wall);
        let mut groups = places.groups.into_iter();
        let mut parts = places.parts.into_iter();
        let mut from = None;
        let sides = seen_sides(arrangement, hidden).map(|side| {
            let all = side.into_iter().map(|items| {
                let rect = groups.next().unwrap_or_default();
                let items = items.into_iter().zip(&mut parts);
                let items = items.map(|(item, rect)| (item, rect.x + rect.width / 2.0));
                let (own, others): (Vec<_>, _) = items.partition(|(other, _)| held.contains(other));
                from = from.or(own.first().zip(own.last()).map(|(a, b)| (a.1 + b.1) / 2.0));
                (rect, others)
            });
            let mut all: Vec<_> = all.collect();
            all.retain(|(_, items)| !items.is_empty());
            all
        });
        Self {
            sides,
            empty: places.empty,
            items: held,
            from,
        }
    }

    /// Where one points to have it as in `look`: the middle, and how much room there should be around it.
    fn place(&self, look: &[Vec<Vec<Item>>; 3]) -> (f32, f32) {
        /// The space between two groups has to be found, and a group is hardly ever missed.
        const OWN: f32 = 28.0;
        const JOINED: f32 = 16.0;
        const BESIDE: f32 = 14.0;
        let has = |group: &Vec<Item>| group.contains(&self.items[0]);
        let mut there = look.iter().enumerate();
        let there = there.find_map(|(side, all)| Some((side, all.iter().position(has)?)));
        let Some((side, number)) = there else {
            return (0.0, JOINED);
        };
        let (group, others) = (&look[side][number], &self.sides[side]);
        if group.len() == self.items.len() {
            let before = number.checked_sub(1).and_then(|at| others.get(at));
            let before = before.map(|(rect, _)| rect.end());
            let after = others.get(number).map(|(rect, _)| rect.x);
            let middle = match (before, after) {
                (Some(before), Some(after)) => (before + after) / 2.0,
                (Some(before), None) => before + BESIDE,
                (None, Some(after)) => after - BESIDE,
                (None, None) => match (self.empty[side], self.from) {
                    (Some(rect), _) => rect.x + rect.width / 2.0,
                    (None, from) => from.unwrap_or_default(),
                },
            };
            return (middle, OWN);
        }
        let at = group.iter().position(|item| *item == self.items[0]);
        let at = at.unwrap_or_default();
        let (rect, items) = &others[number];
        let start = at.checked_sub(1).map_or(rect.x, |before| items[before].1);
        let end = items.get(at).map_or(rect.end(), |(_, x)| *x);
        ((start + end) / 2.0, JOINED)
    }
}

/// The borders between something at 0 with half of its room on this side, and others at these distances with theirs. Those are
/// kept as near as possible to where they are with enough room for each, or less for all if there isn't so much in all.
fn spread(own: f32, by: Vec<(f32, f32)>, whole: f32) -> Vec<f32> {
    let wanted = own / 2.0 + by.iter().map(|(_, room)| room).sum::<f32>();
    let less = (whole / wanted).min(1.0);
    // Where each would begin if they were all as near as they can be. Those that would be too near, or the wrong way round,
    // are moved away from there together, by what's best for them in the middle.
    let (mut begin, mut begins) = (own / 2.0 * less, Vec::new());
    let mut moved: Vec<(f32, usize)> = Vec::new();
    for (by, room) in by {
        let room = room * less;
        moved.push((by - room / 2.0 - begin, 1));
        begins.push((begin, room));
        begin += room;
        while let [.., (before, some), (last, more)] = moved[..]
            && before > last
        {
            let sum = before * some as f32 + last * more as f32;
            moved.truncate(moved.len() - 2);
            moved.push((sum / (some + more) as f32, some + more));
        }
    }
    let most = (whole - begin).max(0.0);
    let each = moved
        .iter()
        .flat_map(|(at, count)| std::iter::repeat_n(*at, *count));
    let mut end = own / 2.0 * less;
    let mut borders = Vec::new();
    for ((begin, room), at) in begins.into_iter().zip(each) {
        let begin = begin + at.clamp(0.0, most);
        borders.push((end + begin) / 2.0);
        end = begin + room;
    }
    borders
}

const SMALL_TILES: (usize, f32, f32) = (4, 32.0, 6.0);

/// Where tiles go under `top`.
fn grid(
    count: usize,
    (left, right): (f32, f32),
    top: f32,
    (columns, tall, gap): (usize, f32, f32),
) -> Vec<Rect> {
    let width = (right - left - gap * (columns - 1) as f32) / columns as f32;
    let tile = |i: usize| {
        Rect::new(
            left + (i % columns) as f32 * (width + gap),
            top + (i / columns) as f32 * (tall + gap),
            width,
            tall,
        )
    };
    (0..count).map(tile).collect()
}

/// How many tiles go beside each other, how tall they are, and between them, for controls that are made of tiles.
pub fn tiles(control: &Control) -> Option<(usize, f32, f32)> {
    match control {
        Control::Themes => Some((COLUMNS, 72.0, 10.0)),
        Control::Layouts => Some((COLUMNS, 100.0, 10.0)),
        Control::Hidden => Some((4, HIDDEN, 6.0)),
        Control::Places | Control::Colors => Some(SMALL_TILES),
        Control::Refs => Some((8, 26.0, 6.0)),
        _ => None,
    }
}

fn place(
    row: &'static Row,
    set: bool,
    y: f32,
    measure: &dyn Fn(&str, f32, bool) -> f32,
    options: &dyn Fn(&Control) -> Vec<String>,
) -> (RowPlace, f32) {
    let (left, right) = (SIDE + WELL + PAD, WIDTH - SIDE - WELL - PAD);
    let whole = |end: f32| Rect::new(SIDE + WELL, y, WIDTH - 2.0 * (SIDE + WELL), end - y);
    if let Some(shape) = tiles(&row.control) {
        let count = options(&row.control).len();
        let tiles = grid(count, (left, right), y + 10.0, shape);
        let least = if row.control == Control::Hidden {
            y + 10.0 + HIDDEN
        } else {
            y
        };
        let end = tiles.last().map_or(least, |tile| tile.bottom());
        let control = Rect::new(left, y + 10.0, right - left, end - y - 10.0);
        return (
            RowPlace {
                row,
                whole: whole(end + 10.0),
                label: None,
                note: None,
                control,
                options: tiles,
                value_end: 0.0,
            },
            end + 10.0,
        );
    }

    if row.control == Control::Field || matches!(row.control, Control::Lines(_)) {
        let tall = match row.control {
            Control::Field => FIELD,
            _ => options(&row.control).len() as f32 * LINE,
        };
        let control = Rect::new(left, y + 10.0, right - left, tall);
        let options = match row.control {
            Control::Field => vec![control],
            _ => Vec::new(),
        };
        let end = control.bottom() + 10.0;
        return (
            RowPlace {
                row,
                whole: whole(end),
                label: None,
                note: None,
                control,
                options,
                value_end: 0.0,
            },
            end,
        );
    }

    let tall = if row.note.is_empty() { 48.0 } else { 58.0 };
    // A field writes its note itself, as it says other things in that place too, and moves its name up for it.
    let noted = !row.note.is_empty() && !row.control.is_field();
    let label = (left, if noted { y + 20.0 } else { y + tall / 2.0 });
    let note = noted.then_some((left, y + 39.0));
    let text = measure(row.label, TEXT, false).max(measure(row.note, SMALL, false));
    let middle = y + tall / 2.0;
    let mut end = y + tall;
    let mut at = |width: f32, height: f32| {
        // Under its name when there's no room beside it.
        if width <= right - left - text - 16.0 {
            Rect::new(right - width, middle - height / 2.0, width, height)
        } else {
            end += height + 6.0;
            Rect::new(left, y + tall - 4.0, width.min(right - left), height)
        }
    };
    let mut places = Vec::new();
    let control = match row.control {
        control if control.is_switch() => at(44.0, 26.0),
        Control::Number { .. } => {
            let whole = at(260.0, 28.0);
            Rect {
                width: 190.0,
                ..whole
            }
        }
        Control::Key | Control::Text(_) => {
            let whole = at(KEY, GROOVE);
            let clear = if set { KEY_CLEAR + INSET } else { 0.0 };
            places.push(Rect {
                width: KEY - clear,
                ..whole
            });
            if set {
                places.push(Rect::new(
                    whole.end() - clear,
                    whole.y + INSET,
                    KEY_CLEAR,
                    KEY_CLEAR,
                ));
            }
            whole
        }
        Control::Fonts => {
            // The button, and under it the fonts while they're unfolded.
            let button = at(KEY, GROOVE);
            let count = options(&row.control).len().saturating_sub(1);
            let tiles = grid(count, (left, right), end, SMALL_TILES);
            places.push(button);
            places.extend(&tiles);
            match tiles.last() {
                Some(last) => {
                    end = last.bottom() + 10.0;
                    let tall = last.bottom() - button.y;
                    Rect::new(left, button.y, right - left, tall)
                }
                None => button,
            }
        }
        Control::Button(_, text) => at((measure(text, TEXT, true) + 32.0).ceil(), GROOVE),
        _ => {
            // All as wide as the widest, so that the thumb keeps its size.
            let names = options(&row.control);
            let count = names.len().max(1) as f32;
            let widest = names
                .iter()
                .map(|name| (measure(name, TEXT, true) + 24.0).ceil())
                .fold(0.0, f32::max);
            let groove = at(widest * count + 2.0 * INSET, GROOVE);
            let width = (groove.width - 2.0 * INSET) / count;
            let option = |i: usize| {
                Rect::new(
                    groove.x + INSET + i as f32 * width,
                    groove.y + INSET,
                    width,
                    groove.height - 2.0 * INSET,
                )
            };
            places.extend((0..names.len()).map(option));
            groove
        }
    };
    (
        RowPlace {
            row,
            whole: whole(end),
            label: Some(label),
            note,
            control,
            options: places,
            value_end: control.x + 260.0,
        },
        end,
    )
}

impl Layout {
    /// What's under a point of the window, with the page scrolled this far in a window this tall.
    pub fn hit(&self, x: f32, y: f32, scroll: f32, tall: f32) -> Option<Target> {
        if y < HEADER {
            if self.close.contains(x, y) {
                return Some(Target::Close);
            }
            return self
                .tabs
                .iter()
                .position(|tab| tab.contains(x, y))
                .map(Target::Page);
        }
        if y >= tall {
            return None;
        }
        let y = y - HEADER + scroll;
        self.rows
            .iter()
            .enumerate()
            .find_map(|(index, place)| match place.row.control {
                control if control.is_switch() => {
                    place.whole.contains(x, y).then_some(Target::Row(index))
                }
                Control::Button(..) => place.control.contains(x, y).then_some(Target::Row(index)),
                Control::Number { .. } => {
                    let Rect {
                        x: left,
                        y: top,
                        width,
                        height,
                    } = place.control;
                    Rect::new(left - 10.0, top, width + 20.0, height)
                        .contains(x, y)
                        .then_some(Target::Row(index))
                }
                _ => place
                    .options
                    .iter()
                    .position(|option| option.contains(x, y))
                    .map(|option| Target::Option(index, option)),
            })
    }

    /// Where it is: in the header, or on the page.
    pub fn rect(&self, target: Target) -> Option<Rect> {
        match target {
            Target::Close => Some(self.close),
            Target::Page(index) => self.tabs.get(index).copied(),
            Target::Row(row) => self.rows.get(row).map(|place| {
                if place.row.control.is_switch() {
                    place.whole
                } else {
                    place.control
                }
            }),
            Target::Option(row, option) => self.rows.get(row)?.options.get(option).copied(),
        }
    }

    /// How far a page can be scrolled.
    pub fn reach(&self, tall: f32) -> f32 {
        (self.height - (tall - HEADER)).max(0.0)
    }

    /// The scroll that shows all of a place, as near as possible to the current one.
    pub fn reveal(&self, rect: Rect, scroll: f32, tall: f32) -> f32 {
        const AIR: f32 = 24.0;
        let view = tall - HEADER;
        let least = rect.bottom() + AIR - view;
        let most = rect.y - AIR;
        (if least > most {
            most
        } else {
            scroll.clamp(least, most)
        })
        .clamp(0.0, self.reach(tall))
    }

    /// The next thing for the keyboard: the tabs, each row, the close button, and around again.
    pub fn step(&self, focus: Option<Target>, page: usize, back: bool) -> Target {
        let stops: Vec<Target> = std::iter::once(Target::Page(page))
            .chain(
                (0..self.rows.len())
                    .filter(|row| !self.rows[*row].is_read())
                    .map(Target::Row),
            )
            .chain([Target::Close])
            .collect();
        let now = focus.and_then(|focus| {
            stops.iter().position(|stop| match (stop, focus) {
                (Target::Page(_), Target::Page(_)) => true,
                (Target::Row(a), Target::Option(b, _)) => *a == b,
                (stop, focus) => *stop == focus,
            })
        });
        let count = stops.len();
        stops[match (now, back) {
            (None, false) => 0,
            (None, true) => count - 1,
            (Some(at), false) => (at + 1) % count,
            (Some(at), true) => (at + count - 1) % count,
        }]
    }
}

#[cfg(test)]
mod tests {
    fn volume() -> crate::settings::Item {
        crate::settings::Item::named("volume").expect("it's built in")
    }

    use crate::settings::test_items::{battery, clock, disk, media, workspaces};
    fn network() -> crate::settings::Item {
        crate::settings::Item::named("network").expect("it's built in")
    }

    use super::*;
    use crate::arrangement::{Part, Side, most_groups};
    use crate::presets::PALETTES;

    fn names(control: &Control) -> Vec<String> {
        match control {
            Control::Choice(options) => options.iter().map(|(_, name)| (*name).into()).collect(),
            Control::Themes => PALETTES.iter().map(|one| one.name.into()).collect(),
            Control::Shades(_) => (0..3).map(|i| format!("Macchiato {i}")).collect(),
            Control::Drives => vec!["C:".into(), "D:".into()],
            Control::Layouts => (0..9).map(|i| format!("Layout {i}")).collect(),
            Control::Places => (0..12).map(|i| format!("Place {i}")).collect(),
            Control::Own => vec!["own".into()],
            Control::Colors => (0..32).map(|i| format!("Colour {i}")).collect(),
            Control::Field => vec!["#000000".into()],
            Control::Refs => (0..31).map(|i| format!("Other {i}")).collect(),
            Control::Fonts => (0..50).map(|i| format!("Font {i}")).collect(),
            Control::Lines(Lines::Update) => Vec::new(),
            Control::Lines(_) => (0..7).map(|i| format!("Line {i}")).collect(),
            Control::Hidden => (1..=12).map(|i| format!("Part {i}")).collect(),
            Control::Monitors => (1..=9).map(|i| format!("Monitor {i}")).collect(),
            _ => Vec::new(),
        }
    }

    fn page(index: usize, settings: &Settings) -> Layout {
        part(index, media(), settings)
    }

    fn part(index: usize, picked: Item, settings: &Settings) -> Layout {
        layout(
            index,
            picked,
            settings,
            &|text, size, _| text.chars().count() as f32 * size * 0.56,
            &names,
        )
    }

    fn all() -> Vec<Layout> {
        let glass = Settings::read(r#"{"skin":"glass"}"#).0;
        let keys = Settings::read(r#"{"keys":{"mute":"Ctrl+Alt+Shift+Win+NumMultiply"}}"#).0;
        let spread = r#"{"bar":{"groupPlacement":"spread"},"arrangement":{"middle":null}}"#;
        let spread = Settings::read(spread).0;
        (0..pages().len())
            .flat_map(|i| {
                [
                    page(i, &Settings::default()),
                    page(i, &glass),
                    page(i, &keys),
                    page(i, &spread),
                ]
            })
            .chain(Item::all().iter().map(|item| part(1, *item, &glass)))
            .collect()
    }

    #[test]
    fn everything_is_on_a_card_and_nothing_overlaps() {
        for layout in all() {
            assert!(layout.dock.x > 90.0 && layout.dock.end() < layout.close.x - 40.0);
            assert!(
                layout
                    .tabs
                    .iter()
                    .all(|tab| tab.x > layout.dock.x && tab.end() < layout.dock.end())
            );
            let mut below = 0.0;
            for place in &layout.rows {
                let Rect { x, y, .. } = place.control;
                assert!(!place.row.control.is_switch() || place.control.width == 44.0);
                assert!(
                    place.row.control == Control::Map
                        || layout.wells.iter().any(|card| card.contains(x, y)
                            && card
                                .contains(place.control.end() - 0.1, place.control.bottom() - 0.1)),
                    "{}",
                    place.row.label
                );
                assert!(y >= below, "{} overlaps the one above", place.row.label);
                below = place.control.bottom();
                assert!(
                    place
                        .options
                        .iter()
                        .all(|o| o.x >= x - 0.01 && o.end() <= place.control.end() + 0.01),
                    "{}",
                    place.row.label
                );
            }
        }
    }

    #[test]
    fn everything_can_be_hit_where_it_is() {
        for layout in all() {
            let rows = layout.rows.iter().enumerate();
            for (index, place) in rows.filter(|(_, place)| !place.is_read()) {
                let targets = if place.options.is_empty() {
                    vec![Target::Row(index)]
                } else {
                    (0..place.options.len())
                        .map(|i| Target::Option(index, i))
                        .collect()
                };
                for target in targets {
                    let rect = layout.rect(target).unwrap();
                    let scroll = layout.reveal(rect, 0.0, HEIGHT);
                    // Groups are under the parts on them, but for the line at their end.
                    let shown = Item::all().len() - Settings::default().hidden().len();
                    let y = match target {
                        Target::Option(_, option)
                            if place.row.control == Control::Map && option >= shown =>
                        {
                            rect.bottom() - 5.0
                        }
                        _ => rect.y + rect.height / 2.0,
                    };
                    let y = y - scroll + HEADER;
                    assert_eq!(
                        layout.hit(rect.x + rect.width / 2.0, y, scroll, HEIGHT),
                        Some(target)
                    );
                }
            }
            assert_eq!(
                layout.hit(layout.close.x + 1.0, 20.0, 300.0, HEIGHT),
                Some(Target::Close)
            );
        }
    }

    #[test]
    fn only_the_picked_part_shows_its_settings() {
        let paths = |item| {
            part(1, item, &Settings::default())
                .rows
                .iter()
                .map(|place| place.row.path)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            paths(clock()),
            [
                "arrangement",
                "hidden.sections",
                "clock.use24h",
                "clock.showSeconds",
                "clock.fullDate",
                "clock.dot",
                "clock.firstDay",
                "clock.weekNumbers",
                "clock.calendars",
                "bar.primaryMonitorOnly",
                "home.player",
                "home.events",
                "home.timer",
                "home.focus",
                "home.todo",
                "home.sound",
                "home.pill",
                "home.border",
                "home.capture",
                "home.captureQuiet",
                "home.work",
                "home.rest",
                "home.longRest",
                "home.rounds",
                "home.keepGoing"
            ]
        );
        for item in Item::all().iter().copied() {
            // The settings button has none of its own.
            assert!(item == Item::Gear || paths(item).len() > 2, "{item:?}");
        }
    }

    #[test]
    fn the_dock_is_the_same_on_every_page() {
        let docks: Vec<Rect> = all().iter().map(|layout| layout.dock).collect();
        assert!(docks.iter().all(|dock| *dock == docks[0]));
    }

    const WALL: Rect = Rect::new(0.0, 0.0, WIDTH - 2.0 * SIDE, MAP);

    fn dragged(from: &Arrangement, hidden: &[Item], held: Held, x: f32) -> (Arrangement, Held) {
        let drops = Drops::new(from, hidden, held, None, WALL);
        drops.get(drops.at(x)).clone()
    }

    fn drag(from: &Arrangement, held: Held, x: f32) -> Arrangement {
        dragged(from, &[], held, x).0
    }

    #[test]
    fn a_joined_pair_is_dropped_everywhere_but_apart() {
        let pair = [clock(), media()];
        let start = Arrangement::default();
        let hidden = [disk(), Item::named("tray").unwrap()];
        let is_whole = |one: &Arrangement| {
            let groups = seen(one, &hidden);
            groups
                .iter()
                .any(|group| group.windows(2).any(|two| two == pair))
        };
        for held in [Held::Pair(pair), Held::Part(volume()), Held::Group(1)] {
            let drops = Drops::new(&start, &hidden, held, Some(pair), WALL);
            let mut there: Vec<Arrangement> = Vec::new();
            for x in 0..WALL.width as i32 {
                let (one, _) = drops.get(drops.at(x as f32));
                assert!(is_whole(one), "{held:?} at {x}");
                if there.last() != Some(one) {
                    there.push(one.clone());
                }
            }
            assert_eq!(there.len(), drops.all.len(), "{held:?}");
        }
        // Taken by its middle it stays, and it goes to a free side as a group of its own.
        let places = map(&start, &hidden, WALL);
        let middle = (places.parts[1].x + places.parts[2].end()) / 2.0;
        let drops = Drops::new(&start, &hidden, Held::Pair(pair), Some(pair), WALL);
        assert_eq!(drops.get(drops.at(middle)).0, start);
        let (left, _) = drops.get(drops.at(places.empty[0].unwrap().x + 20.0));
        assert_eq!(left.groups()[0], pair);
        assert_eq!(left.counts(), [1, 2, 0]);
    }

    /// The middle of where a part is on the map.
    fn part_at(arrangement: &Arrangement, item: Item) -> f32 {
        let order = arrangement.groups().concat();
        let at = order.iter().position(|other| *other == item).unwrap();
        map(arrangement, &[], WALL).parts[at].x + PART / 2.0
    }

    /// All kinds of numbers of groups, with one section in each and the rest in the first, one in the middle or the last.
    fn many() -> Vec<Arrangement> {
        let mut all = Vec::new();
        for left in 0..=most_groups() {
            for center in [0, 1, 3, most_groups()] {
                for right in [0, 2, 4] {
                    let total = left + center + right;
                    if !(1..=most_groups()).contains(&total) {
                        continue;
                    }
                    for rest in [0, total / 2, total - 1] {
                        let mut items = Item::all().iter().copied();
                        let mut groups = (0..total).map(|number| {
                            let more = if number == rest {
                                most_groups() - total
                            } else {
                                0
                            };
                            items.by_ref().take(1 + more).collect()
                        });
                        let mut part = |count| Part(groups.by_ref().take(count).collect());
                        all.push(Arrangement {
                            left: part(left),
                            middle: part(center),
                            right: part(right),
                        });
                    }
                }
            }
        }
        all
    }

    #[test]
    fn parts_of_the_bar_go_where_they_are_dragged() {
        let start = Arrangement::default();
        let part = |from: &Arrangement, item, x| drag(from, Held::Part(item), x);
        // Before one of two, and after it.
        let music = part_at(&start, media());
        assert_eq!(
            part(&start, battery(), music - 8.0).groups()[1],
            [clock(), battery(), media()]
        );
        // At a side without a group it starts one.
        let left = part(&start, battery(), 0.0);
        assert_eq!(
            (left.counts(), &left.left.0[0][..]),
            ([1, 3, 0], &[battery()][..])
        );
        let right = part(&start, battery(), 600.0);
        assert_eq!(
            (right.counts(), &right.right.0[0][..]),
            ([0, 3, 1], &[battery()][..])
        );
        // Between two groups as well, and beside the outer one.
        let places = map(&start, &[], WALL).groups;
        let between = part(&start, battery(), (places[0].end() + places[1].x) / 2.0);
        assert_eq!(between.counts(), [0, 4, 0]);
        assert_eq!(between.groups()[1], [battery()]);
        let beside = part(&start, battery(), places[0].x - 8.0);
        assert_eq!(beside.counts(), [0, 4, 0]);
        assert_eq!(beside.groups()[0], [battery()]);
        // A group that nothing is left of goes.
        let joined = part(&start, workspaces(), music);
        assert_eq!((joined.counts(), joined.groups()[0].len()), ([0, 2, 0], 3));
    }

    #[test]
    fn a_part_can_go_everywhere_and_has_room_to() {
        for start in many() {
            for item in [
                Item::all()[0],
                media(),
                disk(),
                Item::named("power").unwrap(),
            ] {
                let drops = Drops::new(&start, &[], Held::Part(item), None, WALL);
                // Each place once, in order: in each group, and in one of its own around all of them.
                let wanted = start.with_everywhere(item);
                assert_eq!(drops.all.len(), wanted.len());
                for ((there, _), wanted) in drops.all.iter().zip(&wanted) {
                    assert!(there.is_like(wanted), "{there:?} {wanted:?}");
                    assert!(there.groups().iter().all(|group| !group.is_empty()));
                }
                let mut room = vec![0; wanted.len()];
                (0..WALL.width as u32).for_each(|x| room[drops.at(x as f32)] += 1);
                let least = room.iter().min().unwrap();
                // At least a quarter of its share, however many sections there come to be.
                let share = WALL.width as usize / wanted.len();
                let enough = (share / 4).min(10);
                assert!(*least >= enough, "{least} {item:?} {start:?}");
                // Nothing moves by itself.
                assert_eq!(drag(&start, Held::Part(item), part_at(&start, item)), start);
            }
        }
    }

    #[test]
    fn places_give_way_only_as_far_as_they_have_to() {
        let spread =
            |by: &[f32], whole| spread(20.0, by.iter().map(|by| (*by, 20.0)).collect(), whole);
        assert_eq!(spread(&[30.0, 60.0, 90.0], 200.0), [15.0, 45.0, 75.0]);
        assert_eq!(spread(&[50.0, 50.0], 200.0), [20.0, 50.0]);
        assert_eq!(spread(&[5.0, 100.0], 200.0), [10.0, 60.0]);
        assert_eq!(spread(&[195.0, 195.0], 200.0), [85.0, 180.0]);
        assert_eq!(spread(&[1.0, 1.0, 1.0], 35.0), [5.0, 15.0, 25.0]);
    }

    #[test]
    fn hidden_parts_are_not_on_the_map_and_keep_their_places() {
        let start = Arrangement::default();
        let hidden = [clock(), media(), network()];
        let places = map(&start, &hidden, WALL);
        assert_eq!(places.parts.len(), Item::all().len() - hidden.len());
        // A group with only hidden ones isn't there either.
        assert_eq!(places.groups.len(), 2);
        let on = |held, hidden: &[Item], x| dragged(&start, hidden, Held::Part(held), x).0;
        // One that's shown again goes where it's dropped, past what still isn't seen.
        let others = [media(), network()];
        let order = seen(&start, &hidden)[1].clone();
        let at = |item| {
            let before = seen(&start, &hidden).concat();
            places.parts[before.iter().position(|other| *other == item).unwrap()].x
        };
        let there = on(clock(), &others, at(order[1]) + 20.0);
        let groups = seen(&there, &others);
        let now = groups.last().unwrap();
        assert!(
            now.contains(&clock()) && now.len() == order.len() + 1,
            "{now:?}"
        );
        let mut all = there.groups().concat();
        all.retain(|item| *item != clock());
        let mut before = start.groups().concat();
        before.retain(|item| *item != clock());
        assert_eq!(all, before);
        // Where it was, nothing changes.
        let back = map(&start, &others, WALL).groups[1];
        assert_eq!(on(clock(), &others, back.x + back.width / 2.0), start);
    }

    #[test]
    fn groups_go_where_they_are_dragged() {
        // From all in the center to one at each side, as was a choice of its own before.
        let start = Arrangement::default();
        let left = dragged(&start, &[], Held::Group(0), 0.0);
        assert_eq!((left.0.counts(), left.1), ([1, 2, 0], Held::Group(0)));
        let each = dragged(&left.0, &[], Held::Group(2), 600.0);
        assert_eq!((each.0.counts(), each.1), ([1, 1, 1], Held::Group(2)));
        assert_eq!(each.0.groups(), start.groups());
        // And past others at the same side.
        let places = map(&start, &[], WALL).groups;
        let past = dragged(&start, &[], Held::Group(0), places[1].end());
        assert_eq!((past.0.counts(), past.1), ([0, 3, 0], Held::Group(1)));
        assert_eq!(past.0.groups()[1], [workspaces()]);
        // Those that are counted are the ones that are seen.
        let hidden = [workspaces()];
        let to = dragged(&start, &hidden, Held::Group(0), 600.0);
        assert_eq!((to.0.counts(), to.1), ([0, 2, 1], Held::Group(1)));
        assert_eq!(to.0.right.0, [[clock(), media()]]);
    }

    #[test]
    fn everything_is_on_the_map_and_can_be_dropped_into() {
        for start in many() {
            let counts = start.counts();
            let MapPlaces {
                groups,
                parts,
                empty,
            } = map(&start, &[], WALL);
            assert_eq!(groups.len(), start.total());
            assert_eq!(parts.len(), Item::all().len());
            assert_eq!(
                empty.map(|side| side.is_some()),
                counts.map(|count| count == 0)
            );
            let mut all = [groups.clone(), empty.into_iter().flatten().collect()].concat();
            all.sort_by(|a, b| a.x.total_cmp(&b.x));
            let end = all.last().unwrap().end();
            assert!(all[0].x == 12.0 && (end - (WALL.width - 12.0)).abs() < 1.0);
            let apart = |pair: &[Rect]| pair[1].x - pair[0].end() >= 7.0;
            assert!(all.windows(2).all(apart), "{counts:?} {all:?}");
            // Pictures of 17 pixels in the middle of each never touch.
            let apart = |pair: &[Rect]| pair[1].x - pair[0].x >= 22.0;
            assert!(parts.windows(2).all(apart), "{counts:?}");
            for (number, rect) in groups.iter().enumerate() {
                let there = dragged(&start, &[], Held::Group(number), rect.x + rect.width / 2.0);
                assert_eq!(there, (start.clone(), Held::Group(number)));
            }
            // A group or a part goes onto each empty side, even one that's right beside it.
            for (side, rect) in Side::ALL.into_iter().zip(empty) {
                let Some(rect) = rect else { continue };
                let middle = rect.x + rect.width / 2.0;
                for number in 0..groups.len() {
                    let there = drag(&start, Held::Group(number), middle);
                    assert_eq!(there, start.group_moved(number, side, 0));
                }
                let there = drag(&start, Held::Part(clock()), middle);
                let part = [&there.left, &there.middle, &there.right][side as usize];
                assert_eq!(part.0, [[clock()]], "{counts:?} {side:?}");
            }
        }
    }

    #[test]
    fn nothing_on_the_map_changes_its_size_while_it_is_dragged() {
        for start in many() {
            let wide = |arrangement: &Arrangement| {
                let places = map(arrangement, &[], WALL);
                let mut wide: Vec<_> = places.groups.iter().map(|group| group.width).collect();
                wide.sort_by(f32::total_cmp);
                wide
            };
            for x in [0.0, 200.0, 300.0, 600.0] {
                let there = drag(&start, Held::Group(0), x);
                assert_eq!(wide(&there), wide(&start), "{:?}", start.counts());
            }
        }
    }

    #[test]
    fn only_a_key_that_is_set_can_be_cleared() {
        let settings = Settings::read(r#"{"keys":{"mute":"F9"}}"#).0;
        let keys = pages().iter().position(|page| page.id == "keys").unwrap();
        for place in &page(keys, &settings).rows {
            assert_eq!(place.row.control, Control::Key);
            let count = if place.row.path == "keys.mute" { 2 } else { 1 };
            assert_eq!(place.options.len(), count, "{}", place.row.path);
        }
    }

    #[test]
    fn an_update_is_on_top_of_every_page_and_only_moves_the_rest_down() {
        let settings = Settings::default();
        let news = |control: &Control| match control {
            Control::Lines(Lines::Update) => vec!["Quartz 0.1.9 is out.".to_owned()],
            _ => names(control),
        };
        for index in 0..pages().len() {
            let wide = |text: &str, size: f32, _| text.chars().count() as f32 * size * 0.56;
            let with = layout(index, media(), &settings, &wide, &news);
            let without = page(index, &settings);
            let paths: Vec<_> = with.rows.iter().map(|place| place.row.path).collect();
            assert_eq!(paths[..2], ["update.lines", "update.apply"]);
            assert_eq!(with.rows.len(), without.rows.len() + 2);
            assert_eq!(with.titles.len(), without.titles.len());
            let down = with.rows[2].control.y - without.rows[0].control.y;
            assert!(with.rows[1].control.y + with.rows[1].control.height < with.rows[2].control.y);
            for (moved, before) in with.rows[2..].iter().zip(&without.rows) {
                assert!((moved.control.y - before.control.y - down).abs() < 0.01);
            }
        }
    }

    #[test]
    fn rows_that_do_nothing_are_left_out() {
        let has = |layout: &Layout, path| layout.rows.iter().any(|place| place.row.path == path);
        assert!(!has(&page(0, &Settings::default()), "glass.tint"));
        assert!(has(
            &page(0, &Settings::read(r#"{"skin":"glass"}"#).0),
            "glass.tint"
        ));
        assert!(!has(
            &page(
                0,
                &Settings::read(r#"{"skin":"glass","glass":{"backdrop":"solid"}}"#).0
            ),
            "glass.tint"
        ));
    }

    #[test]
    fn tab_goes_around_both_ways() {
        let layout = page(2, &Settings::default());
        let (mut focus, mut seen) = (None, Vec::new());
        for _ in 0..layout.rows.len() + 2 {
            focus = Some(layout.step(focus, 2, false));
            seen.push(focus.unwrap());
        }
        assert_eq!(seen[0], Target::Page(2));
        assert_eq!(*seen.last().unwrap(), Target::Close);
        assert_eq!(layout.step(focus, 2, false), seen[0]);
        assert_eq!(layout.step(Some(seen[0]), 2, true), Target::Close);
        assert_eq!(
            layout.step(Some(Target::Option(0, 0)), 2, false),
            Target::Row(1)
        );
    }
}
