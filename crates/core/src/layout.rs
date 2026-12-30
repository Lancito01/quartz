//! Where everything on the bar goes, in pixels at 100% scaling. Sizes of text come from outside.

use crate::line::Keeps;
use crate::settings::{Gradient, Item, Settings};
use crate::tabs;
use crate::tiling::map;
use crate::track::{Control, Cover, Style};
use std::{ops::Range, sync::LazyLock};

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Span {
    pub x: f32,
    pub width: f32,
}

impl Span {
    pub fn end(self) -> f32 {
        self.x + self.width
    }

    pub fn contains(self, x: f32) -> bool {
        (self.x..self.end()).contains(&x)
    }
}

/// What there is to show, with the widths of its texts.
#[derive(Clone, Debug, Default)]
pub struct Content {
    /// The widgets that show what's playing. They're among the widgets too.
    pub tracks: Vec<(Item, TrackSize)>,
    /// How many rings those have that show several.
    pub rings: Vec<(Item, usize)>,
    /// The widgets that have something to show, and how wide it is for those that aren't a ring.
    pub widgets: Vec<(Item, Option<f32>)>,
    /// How many small pictures each widget with several of them has.
    pub icons: Vec<(Item, usize)>,
    /// The widgets with a row of tabs.
    pub tabs: Vec<(Item, TabsSize)>,
    /// The widgets with a line of words that can be longer.
    pub lines: Vec<(Item, LineSize)>,
    /// Whether to show that clicks go through.
    pub through: bool,
    /// Whether to show that the settings file has mistakes, or that there's a newer version.
    pub warning: bool,
    /// Whether this is the main bar. The others go without the sections that are for the main one only.
    pub main: bool,
}

/// What there is of what's playing.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct TrackSize {
    /// The width of the title.
    pub title: f32,
    /// And that of how far it is, at its widest.
    pub progress: f32,
    pub style: Style,
    /// Whether there are bars, and the icon of the player.
    pub bars: bool,
    pub icon: bool,
}

/// What there is of a line of words and what's beside it.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct LineSize {
    /// The width of what's always said, and with the rest.
    pub short: f32,
    pub long: f32,
    pub keeps: Keeps,
    pub dots: [bool; 2],
    /// How many signs there are.
    pub signs: usize,
    /// The width of what's said to run.
    pub pill: Option<f32>,
}

/// What there is of a row of tabs and what's beside it.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct TabsSize {
    pub style: tabs::Style,
    /// Whether they're narrow. `None` is once it's tight.
    pub thin: Option<bool>,
    /// The width of each name, and whether it's the current one.
    pub tabs: Vec<(f32, bool)>,
    /// The width of the bar's monitor over its height, if there's a map of its windows.
    pub map: Option<f32>,
    pub notes: Vec<NoteSize>,
    /// How many windows have an icon.
    pub windows: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct NoteSize {
    /// Of words. A sign has none.
    pub width: Option<f32>,
    pub stays: bool,
}

/// A row of tabs and what's beside it, from the start of the section.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct TabPlaces {
    pub tabs: Vec<Span>,
    /// The map of the windows.
    pub map: Option<Span>,
    /// One for each, if it's there.
    pub notes: Vec<Option<Span>>,
    /// Those that are words, which are clicked.
    pub words: Vec<usize>,
    /// The icons of windows that have a place.
    pub windows: Vec<Span>,
    /// How many more there are, which has the place of one icon.
    pub more: Option<Span>,
}

/// A line of words, from the start of its section.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct LinePlaces {
    pub text: Span,
    /// Whether it has all of its words.
    pub long: bool,
    pub dots: Vec<Span>,
    /// All of its signs, on one ground.
    pub signs: Option<Span>,
    /// What runs, or is about to start.
    pub pill: Option<Span>,
}

/// What of a track is where, at rest or with the pointer over it.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct TrackParts {
    /// Back, play and next. One that isn't there then has none.
    pub controls: [Option<Span>; 3],
    pub equalizer: Option<Span>,
    /// The icon of the player.
    pub icon: Option<Span>,
    pub title: Span,
}

/// A section with what's playing, from its start.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct TrackPlaces {
    pub rest: TrackParts,
    pub hovered: TrackParts,
    /// The pill or the capsule.
    pub shell: Option<Span>,
    /// The cover, which reaches to an end of the island when nothing is beside it there.
    pub cover: Span,
    /// Whether it does at its left and right. Where it doesn't, it's round by itself.
    pub ends: [bool; 2],
    /// Whether the other one is at its left, if it's one piece with one. The cover is behind both then.
    pub joined: Option<bool>,
}

impl TrackPlaces {
    pub fn parts(&self, hovered: bool) -> &TrackParts {
        if hovered { &self.hovered } else { &self.rest }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub item: Item,
    pub island: usize,
    /// From the start of its island.
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Places {
    /// The font size, which everything goes by.
    pub rem: f32,
    /// One for each group, from the left. One with nothing in it isn't there.
    pub islands: Vec<Option<Span>>,
    /// Whether each has curves at its left and right, or is cut off straight there.
    pub curves: Vec<[bool; 2]>,
    /// What's behind them all.
    pub background: Option<Span>,
    pub items: Vec<Placed>,
    /// Those that are on the bar.
    pub tabs: Vec<(Item, TabPlaces)>,
    pub lines: Vec<(Item, LinePlaces)>,
    pub tracks: Vec<(Item, TrackPlaces)>,
    /// The two that are one piece, with both there.
    pub joined: Option<[Item; 2]>,
    pub icons: Vec<(Item, IconPlaces)>,
    /// The sign for mistakes in the settings file or a newer version, at the end of an island, which is given first.
    pub warning: Option<(usize, Span)>,
}

/// What can be done to need less room.
#[derive(Clone, Copy, PartialEq)]
enum Step {
    /// Lines have only their short words, unless the rest is before others.
    Long,
    PreferredLong,
    /// Tabs get narrow.
    Thin,
    /// The title gets short.
    Title,
    /// The map of the windows goes.
    Layout,
    /// A few icons stand for all windows.
    Icons,
    /// What runs isn't said beside a line.
    Pill,
    /// The section goes, but for what stays of one with tabs.
    Hide(Item),
}

/// What's done first when there's no room.
const OWN_GIVE_WAY: [Step; 7] = [
    Step::Long,
    Step::Thin,
    Step::Title,
    Step::Layout,
    Step::Pill,
    Step::Icons,
    Step::PreferredLong,
];

/// The same with each widget right after the section it names.
static GIVES_WAY: LazyLock<Vec<Step>> = LazyLock::new(|| {
    let mut all = OWN_GIVE_WAY.to_vec();
    let mut waiting: Vec<_> = Item::all()
        .iter()
        .filter_map(|item| Some((*item, item.widget().filter(|spec| !spec.always)?)))
        .collect();
    // One may give way after another, which goes in first.
    loop {
        let before = waiting.len();
        waiting.retain(|(item, spec)| {
            let after =
                |step: &Step| matches!(step, Step::Hide(other) if other.name() == spec.gives_way);
            let at = all.iter().position(after).map(|at| at + 1);
            // Or right before one: `before <name>`.
            let before = spec.gives_way.strip_prefix("before ");
            let before =
                |step: &Step| matches!(step, Step::Hide(other) if Some(other.name()) == before);
            let at = at.or_else(|| all.iter().position(before));
            // Before anything, but for what only takes room off others.
            let at = match spec.gives_way {
                "layout" => all
                    .iter()
                    .position(|step| *step == Step::Layout)
                    .map(|at| at + 1),
                "first" => Some(
                    all.iter()
                        .position(|step| *step == Step::Title)
                        .unwrap_or_default(),
                ),
                // After all that only gets shorter, but for words that are before others.
                "late" => all.iter().position(|step| *step == Step::PreferredLong),
                // After everything that only gets shorter, and all that doesn't go after this.
                "last" => Some(all.len()),
                // Right after the title has got short.
                "early" => all
                    .iter()
                    .position(|step| *step == Step::Title)
                    .map(|at| at + 1),
                _ => at,
            };
            at.inspect(|at| all.insert(*at, Step::Hide(*item)))
                .is_none()
        });
        if waiting.len() == before {
            break;
        }
    }
    all.extend(waiting.into_iter().map(|one| Step::Hide(one.0)));
    all
});

/// How many places the icons of windows have when it's tight, with that of how many more there are.
const ICON_SLOTS: usize = 4;
/// How much longer than its room a title can be to get more of it, in font sizes.
const ALMOST: f32 = 2.0;

/// What the parts look like by the room there is.
#[derive(Clone, Copy)]
struct Room {
    long: bool,
    preferred_long: bool,
    thin: bool,
    long_title: bool,
    layout: bool,
    all_icons: bool,
    pill: bool,
    /// Of which rows of tabs, by a bit for the place of each, only the notes are left that stay.
    bare: u32,
}

impl Room {
    /// With all the room there can be.
    fn enough() -> Self {
        Self {
            long: true,
            preferred_long: true,
            thin: false,
            long_title: true,
            layout: true,
            all_icons: true,
            pill: true,
            bare: 0,
        }
    }

    fn give_way(&mut self, step: Step, content: &Content) {
        match step {
            Step::Long => self.long = false,
            Step::PreferredLong => self.preferred_long = false,
            Step::Thin => self.thin = true,
            Step::Title => self.long_title = false,
            Step::Layout => self.layout = false,
            Step::Pill => self.pill = false,
            Step::Icons => self.all_icons = false,
            Step::Hide(item) => {
                let at = content.tabs.iter().position(|one| one.0 == item);
                self.bare |= at.map_or(0, bit);
            }
        }
    }
}

fn bit(at: usize) -> u32 {
    1u32.checked_shl(at as u32).unwrap_or_default()
}

/// The tabs, what's beside them, and how wide that is together.
fn tabs(rem: f32, content: &Content, room: Room, item: Item) -> Option<(TabPlaces, f32)> {
    let at = content.tabs.iter().position(|one| one.0 == item)?;
    let ours = &content.tabs[at].1;
    let bare = room.bare & bit(at) != 0;
    let thin = ours.thin.unwrap_or(room.thin);
    let gap = match ours.style {
        tabs::Style::Keys => 0.5,
        tabs::Style::Track => 0.0,
        tabs::Style::String => 0.125,
        tabs::Style::Solid => 0.375,
    } * rem;
    let mut places = TabPlaces::default();
    let mut x = 0.0;
    for &(text, current) in ours.tabs.iter().filter(|_| !bare) {
        let width = match ours.style {
            tabs::Style::String if !current => 1.5 * rem,
            tabs::Style::String => (text + rem).max(2.75 * rem),
            _ if thin => (text + 0.6 * rem).max(2.0 * rem),
            _ => (text + 1.25 * rem).max(2.5 * rem),
        };
        places.tabs.push(Span { x, width });
        x += width + gap;
    }
    let mut end = (x - gap).max(0.0);
    // Whatever's there has its own space before it, unless it's the first.
    let mut next = |space: f32, width: f32| {
        let span = Span {
            x: if end > 0.0 { end + space * rem } else { 0.0 },
            width,
        };
        end = span.end();
        span
    };
    if let Some(ratio) = ours.map.filter(|_| room.layout && !bare) {
        // It has some room of its own around it.
        places.map = Some(next(0.25, map::width(rem, ratio)));
    }
    for (at, note) in ours.notes.iter().enumerate() {
        let there = !bare || note.stays;
        places.notes.push(there.then(|| match note.width {
            Some(width) => next(0.6, width),
            None => next(if note.stays { 0.4 } else { 0.5 }, 1.2 * rem),
        }));
        places.words.extend(note.width.map(|_| at));
    }
    if ours.windows > 0 && !bare {
        let few = !room.all_icons && ours.windows > ICON_SLOTS;
        let count = if few { ICON_SLOTS - 1 } else { ours.windows };
        places.windows = (0..count)
            .map(|index| next(if index == 0 { 0.6 } else { 0.3 }, 1.25 * rem))
            .collect();
        places.more = few.then(|| next(0.25, 1.75 * rem));
    }
    Some((places, end))
}

/// Of the signs beside a line, by the font size: around them, each, and between them.
pub const SIGN_PAD: f32 = 0.45;
pub const SIGN: f32 = 1.05;
pub const SIGN_GAP: f32 = 0.3;

fn signs_width(count: usize) -> f32 {
    2.0 * SIGN_PAD + count as f32 * SIGN + count.saturating_sub(1) as f32 * SIGN_GAP
}

fn line(rem: f32, content: &Content, room: Room, item: Item) -> Option<(LinePlaces, f32)> {
    let ours = content.lines.iter().find(|one| one.0 == item)?.1;
    let (dot, gap) = (0.35 * rem, 0.5 * rem);
    let [before, after] = ours.dots;
    let long = match ours.keeps {
        Keeps::Auto => room.long,
        Keeps::Preferred => room.preferred_long,
        Keeps::Always => true,
        Keeps::Never => false,
    };
    let text = Span {
        x: if before { dot + gap } else { 0.0 },
        width: if long { ours.long } else { ours.short },
    };
    let mut dots = Vec::new();
    dots.extend(before.then_some(Span { x: 0.0, width: dot }));
    dots.extend(after.then_some(Span {
        x: text.end() + gap,
        width: dot,
    }));
    let width = dots.last().map_or(0.0, |dot| dot.end()).max(text.end());
    // They stay however little room there is, as nobody should miss them.
    let signs = (ours.signs > 0).then(|| Span {
        x: width + 0.6 * rem,
        width: signs_width(ours.signs) * rem,
    });
    let width = signs.map_or(width, |signs| signs.end());
    let pill = ours.pill.filter(|_| room.pill);
    let pill = pill.map(|wide| Span {
        x: width + 0.7 * rem,
        width: wide,
    });
    let width = pill.map_or(width, |pill| pill.end());
    let places = LinePlaces {
        text,
        long,
        dots,
        signs,
        pill,
    };
    Some((places, width))
}

/// All of what's playing but the cover, and how wide it is.
fn track(
    settings: &Settings,
    content: &Content,
    room: Room,
    item: Item,
) -> Option<(TrackPlaces, f32)> {
    let rem = settings.theme.font_size;
    let ours = content.tracks.iter().find(|one| one.0 == item)?.1;
    let style = ours.style;
    let (button, bead) = (1.75 * rem, 1.7 * rem);
    let skips = !content.through;

    // Everything from `x` on, in the order it's in.
    let line = |x: f32, controls: [Option<Span>; 3]| {
        let mut x = x;
        let equalizer = ours.bars.then(|| {
            let span = Span {
                x,
                width: 2.5 * rem,
            };
            x = span.end();
            span
        });
        let icon = ours.icon.then(|| {
            let span = Span {
                x: x + if x > 0.0 { 0.4 * rem } else { 0.0 },
                width: 1.2 * rem,
            };
            x = span.end();
            span
        });
        TrackParts {
            controls,
            equalizer,
            icon,
            title: Span {
                x: x + if x > 0.0 { 0.5 * rem } else { 0.0 },
                width: 0.0,
            },
        }
    };
    let row = |from: f32, width: f32| {
        let mut x = from;
        let there = [skips, true, skips].map(|there| {
            there.then(|| {
                let span = Span { x, width };
                x = span.end();
                span
            })
        });
        (there, x)
    };
    let inset = 0.15 * rem;
    let (mut rest, mut hovered, mut shell) = match style {
        Style::Pill => {
            let (controls, end) = row(inset, bead);
            let parts = line(end + inset, controls);
            let shell = Span {
                x: 0.0,
                width: end + inset,
            };
            (parts.clone(), parts, Some(shell))
        }
        Style::Capsule => {
            let (controls, end) = row(inset, button);
            let parts = line(end, controls);
            (parts.clone(), parts, Some(Span::default()))
        }
        // Play stays where it is, and the others come out behind it, or a click on it would hit another.
        Style::Tucked => {
            let play = Span {
                x: 0.0,
                width: 2.0 * rem,
            };
            let more = [0.0, 1.0].map(|at| Span {
                x: play.end() + at * button,
                width: button,
            });
            let out = [Some(more[0]), Some(play), Some(more[1])];
            let rest = line(play.end(), [None, Some(play), None]);
            (rest, line(more[1].end(), out), None)
        }
        Style::Off => {
            let parts = line(0.0, [None; 3]);
            (parts.clone(), parts, None)
        }
        // They come out between the bars and the title.
        Style::Modern => {
            let rest = line(0.0, [None; 3]);
            let from = (rest.icon.unwrap_or(rest.title).x - 0.25 * rem).max(0.0);
            let out = [0.0, 1.0, 2.0].map(|at| {
                Some(Span {
                    x: from + at * button,
                    width: button,
                })
            });
            let shift = 3.0 * button;
            let moved = |span: Span| Span {
                x: span.x + shift,
                ..span
            };
            let hovered = TrackParts {
                controls: out,
                icon: rest.icon.map(moved),
                title: moved(rest.title),
                ..rest
            };
            (rest, hovered, None)
        }
    };
    // Room for what comes out is kept beside the title, so that the island doesn't change its width under the pointer.
    let shift = hovered.title.x - rest.title.x;
    let least = ours.progress.max(4.0 * rem) + shift;
    let most = if room.long_title { 14.0 } else { 6.0 } * rem;
    let text = ours.title.ceil();
    // One that's hardly longer has all of its room: it would lose a part of a letter, and there's nothing to scroll for.
    let most = if text <= most + ALMOST * rem {
        text.max(most)
    } else {
        most
    };
    rest.title.width = text.clamp(6.0 * rem, most).max(least);
    hovered.title.width = rest.title.width - shift;
    let mut width = rest.title.end();
    if let Some(shell) = shell.as_mut().filter(|_| style == Style::Capsule) {
        width += 0.75 * rem;
        shell.width = width;
    }
    let places = TrackPlaces {
        rest,
        hovered,
        shell,
        cover: Span::default(),
        ends: [false; 2],
        joined: None,
    };
    Some((places, width))
}

/// Whether a section is on this bar, with something to show.
fn show(settings: &Settings, content: &Content, item: Item) -> bool {
    let sections = &settings.sections;
    if !content.main && settings.bar.primary_monitor_only.contains(&item) {
        return false;
    }
    match item {
        // Nobody can click it then.
        Item::Gear => !content.through && sections.gear,
        _ => {
            content.widgets.iter().any(|one| one.0 == item)
                // The pictures still say something while nobody can click them.
                && !(content.through && content.icons.contains(&(item, 0)))
                && item.widget().is_some_and(|spec| {
                    sections.on(spec) && !(content.through && spec.clicks)
                })
        }
    }
}

/// Small pictures, from the start of their section, and after them what opens the flyout.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct IconPlaces {
    pub pins: Vec<Span>,
    /// Not while clicks go through.
    pub more: Option<Span>,
}

fn icons(rem: f32, content: &Content, pins: usize) -> (IconPlaces, f32) {
    const GAP: f32 = 0.5;
    let mut end = -GAP * rem;
    let mut next = |width: f32| {
        let span = Span {
            x: end + GAP * rem,
            width: width * rem,
        };
        end = span.end();
        span
    };
    let places = IconPlaces {
        pins: (0..pins).map(|_| next(crate::flyout::PICTURE)).collect(),
        more: (!content.through).then(|| next(1.2)),
    };
    (places, end.max(0.0))
}

/// Where each ring is of a section that has several, from its start.
pub fn ring_x(rem: f32, at: usize) -> f32 {
    (2.0 + DIAL_GAP) * rem * at as f32
}

/// Between dials, by the font size.
const DIAL_GAP: f32 = 0.4;

/// How wide a widget is that isn't a ring.
fn labelled(content: &Content, item: Item) -> Option<f32> {
    content.widgets.iter().find(|one| one.0 == item)?.1
}

fn rings(content: &Content, item: Item) -> Option<usize> {
    Some(content.rings.iter().find(|one| one.0 == item)?.1)
}

/// The dials stand closer together than other things do.
fn is_dial(content: &Content, item: Item) -> bool {
    let is_wide = content.tracks.iter().any(|one| one.0 == item)
        || content.tabs.iter().any(|one| one.0 == item)
        || content.lines.iter().any(|one| one.0 == item);
    item.widget().is_some() && labelled(content, item).is_none() && !is_wide || item == Item::Gear
}

/// Where each island starts, given their widths, and what has to be in the center: in which island, and how far from its start.
fn starts(
    settings: &Settings,
    bar_width: f32,
    widths: &[Option<f32>],
    anchor: Option<(usize, f32)>,
) -> Vec<f32> {
    let bar = &settings.bar;
    let gap = bar.group_gap + 2.0 * settings.flare();
    let (from, to) = limits(settings, bar_width);
    // Of some that are side by side: up to the start of the next one, and without the space after the last.
    let before = |some: Range<usize>| -> f32 {
        let there = widths[some].iter().flatten();
        there.map(|width| width + gap).sum()
    };
    let long = |some: Range<usize>| (before(some) - gap).max(0.0);
    // Off the wanted place by as little as it can, and by the same on both sides without any room.
    let between = |wanted: f32, low: f32, high: f32| {
        if low > high {
            ((low + high) / 2.0).max(0.0)
        } else {
            wanted.clamp(low, high)
        }
    };
    let center = if bar.keep_middle_centered || !settings.reaches_sides() {
        bar_width / 2.0
    } else {
        (from + to) / 2.0
    };
    // Some of them in a row, with their middle or what's pinned in the center, as far as there's room.
    let centered = |some: Range<usize>, low: f32, high: f32| {
        let long = long(some.clone());
        let along = anchor.map_or(long / 2.0, |(island, x)| before(some.start..island) + x);
        between(center - along, low, high - long)
    };
    let mut starts = vec![0.0; widths.len()];
    let mut row = |some: Range<usize>, first: f32| {
        let mut x = first;
        for number in some {
            starts[number] = x;
            x += before(number..number + 1);
        }
    };
    let [left, middle, right] = settings.arrangement.sides();
    let first = centered(
        middle.clone(),
        from + before(left.clone()),
        to - before(right.clone()),
    );
    row(left, from);
    row(middle, first);
    row(right.clone(), to - long(right));
    starts
}

/// What the islands have between them.
fn limits(settings: &Settings, bar_width: f32) -> (f32, f32) {
    let bar = &settings.bar;
    if settings.reaches_sides() {
        (bar.outer_margin_left, bar_width - bar.outer_margin_right)
    } else {
        let free = if bar.attached {
            settings.flare()
        } else {
            bar.margin
        };
        (free, bar_width - free)
    }
}

pub fn places(settings: &Settings, bar_width: f32, content: &Content) -> Places {
    let rem = settings.theme.font_size;
    let pad = 0.75 * rem;

    let width = |item, room: Room| match (
        rings(content, item),
        content.icons.iter().find(|one| one.0 == item),
    ) {
        (Some(many), _) => ring_x(rem, many) - DIAL_GAP * rem,
        (_, Some(&(_, pins))) => icons(rem, content, pins).1,
        _ => {
            let wide = track(settings, content, room, item).map(|one| one.1);
            let wide = wide.or_else(|| Some(tabs(rem, content, room, item)?.1));
            let wide = wide.or_else(|| Some(line(rem, content, room, item)?.1));
            wide.unwrap_or_else(|| labelled(content, item).unwrap_or(2.0 * rem))
        }
    };
    let join = |a: Item, b: Item| settings.pair([a, b]).is_some_and(|pair| pair.on);
    let between = |a, b| {
        if is_dial(content, a) && is_dial(content, b) {
            DIAL_GAP * rem
        } else if join(a, b) {
            0.7 * pad
        } else {
            pad
        }
    };
    let measure = |items: &[Item], room: Room| {
        let gaps: f32 = items.windows(2).map(|pair| between(pair[0], pair[1])).sum();
        items.iter().map(|item| width(*item, room)).sum::<f32>() + gaps + 2.0 * pad
    };

    let mut islands = settings.arrangement.groups();
    for island in &mut islands {
        island.retain(|item| show(settings, content, *item));
    }
    let mark = if content.warning {
        1.2 * rem + pad
    } else {
        0.0
    };
    let all = |islands: &[Vec<Item>], room: Room| {
        let there: Vec<f32> = islands
            .iter()
            .filter(|island| !island.is_empty())
            .map(|island| measure(island, room).round())
            .collect();
        there.iter().sum::<f32>()
            + mark
            + (settings.bar.group_gap + 2.0 * settings.flare())
                * there.len().saturating_sub(1) as f32
    };
    let (from, to) = limits(settings, bar_width);
    let mut room = Room::enough();
    // Any piece of one with tabs can be off or have nothing to say.
    let has_tabs = |item: Item| content.tabs.iter().any(|one| one.0 == item);
    let clear = |islands: &mut Vec<Vec<Item>>, room: Room| {
        for island in islands {
            island.retain(|item| !has_tabs(*item) || width(*item, room) > 0.0);
        }
    };
    clear(&mut islands, room);
    for &step in GIVES_WAY.iter() {
        if all(&islands, room) <= to - from {
            break;
        }
        room.give_way(step, content);
        clear(&mut islands, room);
        if let Step::Hide(item) = step
            && !has_tabs(item)
        {
            islands
                .iter_mut()
                .for_each(|island| island.retain(|other| *other != item));
        }
    }

    // The first island there is has it.
    let marked = islands
        .iter()
        .position(|items| !items.is_empty())
        .filter(|_| mark > 0.0);
    let numbered = islands.iter().enumerate();
    let widths: Vec<_> = numbered
        .map(|(number, items)| {
            let more = if marked == Some(number) { mark } else { 0.0 };
            (!items.is_empty()).then(|| (measure(items, room) + more).round())
        })
        .collect();
    let anchor = settings.pinned().and_then(|item| {
        let find = |item: Item| {
            let mut numbered = islands.iter().enumerate();
            numbered.find_map(|(island, items)| {
                Some((island, items.iter().position(|other| *other == item)?))
            })
        };
        // Two that are joined are in the center as one, and what's left of them while one doesn't show.
        let pair = settings.joined().filter(|pair| pair.contains(&item));
        let (island, at) = find(item).or_else(|| pair.into_iter().flatten().find_map(find))?;
        let items = &islands[island];
        let with_next = |at: usize| items.get(at + 1).is_some_and(|next| join(items[at], *next));
        let first = if at > 0 && with_next(at - 1) {
            at - 1
        } else {
            at
        };
        let last = if with_next(at) { at + 1 } else { at };
        // Everything up to there, with the space at both ends taken off again on one side.
        let end = |at: usize| measure(&items[..=at], room) - pad;
        let start = end(first) - width(items[first], room);
        Some((island, (start + end(last)) / 2.0))
    });
    let starts = starts(settings, bar_width, &widths, anchor);

    let bar = &settings.bar;
    let mut curves = vec![[true; 2]; islands.len()];
    if bar.attach_sides {
        let [mut left, _, mut right] = settings.arrangement.sides();
        let there = |number: &usize| widths[*number].is_some();
        if let Some(first) = left.find(there) {
            curves[first][0] = false;
        }
        if let Some(last) = right.rfind(there) {
            curves[last][1] = false;
        }
    }

    // Whole pixels, so that text stays sharp.
    let there = |item: Item| islands.iter().flatten().any(|other| *other == item);
    let mut places = Places {
        rem,
        islands: vec![None; islands.len()],
        tabs: content
            .tabs
            .iter()
            .filter(|one| there(one.0))
            .filter_map(|&(item, _)| Some((item, tabs(rem, content, room, item)?.0)))
            .collect(),
        lines: content
            .lines
            .iter()
            .filter(|one| there(one.0))
            .filter_map(|&(item, _)| Some((item, line(rem, content, room, item)?.0)))
            .collect(),
        icons: content
            .icons
            .iter()
            .map(|&(item, pins)| (item, icons(rem, content, pins).0))
            .collect(),
        curves: curves.clone(),
        background: (bar.gradient != Gradient::Disabled).then_some(Span {
            x: 0.0,
            width: bar_width,
        }),
        ..Places::default()
    };
    for (number, items) in islands
        .iter()
        .enumerate()
        .filter(|(_, items)| !items.is_empty())
    {
        let marked = marked == Some(number);
        let island = Span {
            x: starts[number].round(),
            width: widths[number].unwrap_or_default(),
        };
        let end = |side: usize| {
            pad + if curves[number][side] {
                settings.flare()
            } else {
                0.0
            }
        };
        if marked {
            // The space is before the sign.
            places.warning = Some((
                number,
                Span {
                    x: island.width - mark,
                    width: mark - pad,
                },
            ));
        }
        let mut x = pad;
        for (index, &item) in items.iter().enumerate() {
            let span = Span {
                x,
                width: width(item, room),
            };
            if let Some((track, _)) = track(settings, content, room, item) {
                let beside = |at: Option<usize>| {
                    let other = *items.get(at?)?;
                    join(item, other).then(|| width(other, room) + between(item, other))
                };
                let left = beside(index.checked_sub(1));
                let right = beside(Some(index + 1)).filter(|_| left.is_none());
                let ends = [
                    index == usize::from(left.is_some()),
                    index + 1 + usize::from(right.is_some()) == items.len() && !marked,
                ];
                // Beside something else it goes halfway there, so that nothing on it touches its edge.
                let to_end = |side: usize| if ends[side] { end(side) } else { pad / 2.0 };
                let before = left.unwrap_or_default() + to_end(0);
                let after = right.unwrap_or_default() + to_end(1);
                let track = TrackPlaces {
                    cover: Span {
                        x: -before,
                        width: span.width + before + after,
                    },
                    ends,
                    joined: left.or(right).map(|_| left.is_some()),
                    ..track
                };
                places.tracks.push((item, track));
            }
            if let Some(&next) = items.get(index + 1).filter(|next| join(item, **next)) {
                places.joined.get_or_insert([item, next]);
            }
            places.items.push(Placed {
                item,
                island: number,
                span,
            });
            x = span.end()
                + items
                    .get(index + 1)
                    .map_or(0.0, |next| between(item, *next));
        }
        places.islands[number] = Some(island);
    }
    places
}

/// How much of the cover shows along its width: places and opacities, both from 0 to 1. It shows in full over the 40% it
/// starts from, then eases out, and is gone `end` before the other side, where a rounded corner can begin.
pub fn cover_stops(art: Cover, end: f32) -> Vec<(f32, f32)> {
    let gone = (1.0 - end).clamp(0.5, 1.0);
    let fade = (0..=8)
        .map(|i| i as f32 / 8.0)
        .map(|t| (0.4 + (gone - 0.4) * t, 1.0 - t * t * (3.0 - 2.0 * t)));
    match art {
        Cover::Off => vec![(0.0, 0.0), (1.0, 0.0)],
        Cover::Full => vec![(0.0, 1.0), (1.0, 1.0)],
        Cover::Left => fade.collect(),
        Cover::Right => fade.rev().map(|(at, alpha)| (1.0 - at, alpha)).collect(),
        Cover::Center => {
            let right: Vec<_> = fade.map(|(at, alpha)| (0.5 + at / 2.0, alpha)).collect();
            right
                .iter()
                .rev()
                .map(|&(at, alpha)| (1.0 - at, alpha))
                .chain(right.iter().copied())
                .collect()
        }
    }
}

/// The same behind two sections that are one piece. Where something else follows on the bar, it's eased out over
/// `soft` of the width, so that nobody sees where they end.
pub fn joined_stops(art: Cover, end: f32, ends: [bool; 2], soft: f32) -> Vec<(f32, f32)> {
    let stops = cover_stops(art, end);
    let of = |at: f32| {
        let next = stops.partition_point(|stop| stop.0 < at);
        let (Some(after), Some(before)) = (stops.get(next), next.checked_sub(1)) else {
            return stops[next.min(stops.len() - 1)].1;
        };
        let before = stops[before];
        before.1 + (after.1 - before.1) * (at - before.0) / (after.0 - before.0).max(0.001)
    };
    let eased = |away: f32, free: bool| {
        let t = if free { 1.0 } else { (away / soft).min(1.0) };
        t * t * (3.0 - 2.0 * t)
    };
    (0..=48)
        .map(|i| i as f32 / 48.0)
        .map(|at| (at, of(at) * eased(at, ends[0]) * eased(1.0 - at, ends[1])))
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// One of a widget's tabs, by its place in the row. What's between them is the widget as a whole.
    Tab(Item, usize),
    /// The map of the windows beside them.
    Map(Item),
    /// Words beside them, by the place among the notes.
    Note(Item, usize),
    /// By the place of its icon.
    Window(Item, usize),
    /// The sign for mistakes in the settings file, or a newer version.
    Warning,
    /// One of the controls of what's playing.
    Control(Item, Control),
    /// One of the small pictures of a widget, by its place.
    Icon(Item, usize),
    /// Anything else, as a whole.
    Item(Item),
}

fn away_from(span: Span, x: f32) -> f32 {
    (span.x - x).max(x - span.end()).max(0.0)
}

impl Places {
    /// What's at `x`, measured from the start of the bar. The height doesn't count, so the edge of the screen works too. The
    /// controls of what's playing are elsewhere while the pointer is known to be on it, which is `hovered` then.
    pub fn hit(&self, x: f32, hovered: Option<Item>) -> Option<Hit> {
        if self.on_warning(x) {
            return Some(Hit::Warning);
        }
        let number = self.island_at(x)?;
        let island = self.islands[number]?;
        let inside = x - island.x;
        // What's between two belongs to the nearer one.
        let away = |span: Span| away_from(span, inside);
        let placed = self
            .items
            .iter()
            .filter(|placed| placed.island == number)
            .min_by(|a, b| away(a.span).total_cmp(&away(b.span)))?;
        let inside = inside - placed.span.x;
        if let Some(places) = self.tabs_of(placed.item) {
            return Some(self.hit_tabs(placed.item, places, inside));
        }
        Some(match (placed.item, self.track(placed.item)) {
            (item, Some(track)) => {
                let parts = track.parts(hovered == Some(item));
                let [back, play, next] = parts.controls;
                // Without controls the bars aren't one either.
                let none = track.hovered.controls.iter().all(Option::is_none);
                let whole = Hit::Item(item);
                let control = |which| Hit::Control(item, which);
                let bars = if none { whole } else { control(Control::Play) };
                [
                    (back, control(Control::Previous)),
                    (play, control(Control::Play)),
                    (next, control(Control::Next)),
                    (parts.equalizer, bars),
                    (parts.icon, whole),
                    (Some(parts.title), whole),
                ]
                .into_iter()
                .filter_map(|(span, hit)| Some((away_from(span?, inside), hit)))
                .min_by(|a, b| a.0.total_cmp(&b.0))?
                .1
            }
            (item, _) => match self.icons_of(item) {
                Some(places) => {
                    let pins = places.pins.iter().enumerate();
                    let pins =
                        pins.map(|(at, span)| (away_from(*span, inside), Hit::Icon(item, at)));
                    let more = places.more.iter();
                    let more = more.map(|span| (away_from(*span, inside), Hit::Item(item)));
                    pins.chain(more).min_by(|a, b| a.0.total_cmp(&b.0))?.1
                }
                None => Hit::Item(item),
            },
        })
    }

    fn hit_tabs(&self, item: Item, places: &TabPlaces, inside: f32) -> Hit {
        // The icons and words are small, so half the space around them is theirs too.
        let near = |span: &Span| {
            (span.x - 0.15 * self.rem..span.end() + 0.15 * self.rem).contains(&inside)
        };
        let mut words = places.words.iter().copied();
        if let Some(index) = places.tabs.iter().position(|span| span.contains(inside)) {
            Hit::Tab(item, index)
        } else if places.map.is_some_and(|span| span.contains(inside)) {
            Hit::Map(item)
        } else if let Some(at) = words.find(|at| places.notes[*at].as_ref().is_some_and(near)) {
            Hit::Note(item, at)
        } else if let Some(index) = places.windows.iter().position(near) {
            Hit::Window(item, index)
        } else {
            Hit::Item(item)
        }
    }

    /// Where the tabs of a widget are and what's beside them, from the start of its section.
    pub fn tabs_of(&self, item: Item) -> Option<&TabPlaces> {
        self.tabs.iter().find(|one| one.0 == item).map(|one| &one.1)
    }

    /// Where a widget's line is and what's beside it, from the start of its section.
    pub fn line_of(&self, item: Item) -> Option<&LinePlaces> {
        self.lines
            .iter()
            .find(|one| one.0 == item)
            .map(|one| &one.1)
    }

    /// Where the parts of what's playing are, from the start of its section.
    pub fn track(&self, item: Item) -> Option<&TrackPlaces> {
        self.tracks
            .iter()
            .find(|one| one.0 == item)
            .map(|one| &one.1)
    }

    /// The section with what's playing that this is on.
    pub fn track_under(&self, hit: Option<Hit>) -> Option<Item> {
        match hit? {
            Hit::Control(item, _) => Some(item),
            Hit::Item(item) => self.track(item).map(|_| item),
            _ => None,
        }
    }

    /// Where the small pictures of a widget are, from the start of its section.
    pub fn icons_of(&self, item: Item) -> Option<&IconPlaces> {
        self.icons
            .iter()
            .find(|one| one.0 == item)
            .map(|one| &one.1)
    }

    /// Whether the warning is at `x`, with half the space around it.
    fn on_warning(&self, x: f32) -> bool {
        self.warning.is_some_and(|(number, span)| {
            self.islands[number].is_some_and(|island| {
                let inside = x - island.x;
                (span.x - 0.3 * self.rem..span.end() + 0.3 * self.rem).contains(&inside)
            })
        })
    }

    /// Which island is at `x`.
    pub fn island_at(&self, x: f32) -> Option<usize> {
        self.islands
            .iter()
            .position(|island| island.is_some_and(|span| span.contains(x)))
    }

    pub fn item(&self, item: Item) -> Option<Placed> {
        self.items
            .iter()
            .copied()
            .find(|placed| placed.item == item)
    }

    /// Whose pill is at `x`, measured from the start of the bar.
    pub fn pill_at(&self, x: f32) -> Option<Item> {
        self.lines.iter().find_map(|(item, line)| {
            let placed = self.item(*item)?;
            let island = self.islands[placed.island]?;
            let inside = x - island.x - placed.span.x;
            line.pill?.contains(inside).then_some(*item)
        })
    }
}

#[cfg(test)]
mod tests {
    fn volume() -> crate::settings::Item {
        crate::settings::Item::named("volume").expect("it's built in")
    }

    use crate::settings::test_items::{battery, clock, cpu, disk, media, memory, workspaces};
    fn network() -> crate::settings::Item {
        crate::settings::Item::named("network").expect("it's built in")
    }

    use super::*;

    fn power() -> Item {
        Item::named("power").unwrap()
    }

    /// What's playing, with a title as wide as that.
    fn track(title: f32) -> Vec<(Item, TrackSize)> {
        let size = TrackSize {
            title,
            progress: 70.0,
            bars: true,
            icon: true,
            ..TrackSize::default()
        };
        vec![(media(), size)]
    }

    fn the_track(places: &Places) -> TrackPlaces {
        places.track(media()).expect("it's there").clone()
    }

    const LINE: LineSize = LineSize {
        short: 60.0,
        long: 180.0,
        keeps: Keeps::Auto,
        dots: [false; 2],
        signs: 0,
        pill: None,
    };

    /// As usual, but with this line.
    fn with_line(line: LineSize) -> Content {
        Content {
            lines: vec![(clock(), line)],
            ..content()
        }
    }

    fn the_line(places: &Places) -> LinePlaces {
        places.line_of(clock()).expect("it's there").clone()
    }

    fn three_tabs() -> TabsSize {
        TabsSize {
            tabs: vec![(8.0, false), (8.0, true), (8.0, false)],
            ..TabsSize::default()
        }
    }

    const SIGN: NoteSize = NoteSize {
        width: None,
        stays: false,
    };
    /// A sign that's always there.
    const STAYS: NoteSize = NoteSize {
        width: None,
        stays: true,
    };

    fn words(width: f32) -> NoteSize {
        NoteSize {
            width: Some(width),
            stays: false,
        }
    }

    /// As usual, but with these tabs.
    fn with_tabs(tabs: TabsSize) -> Content {
        Content {
            tabs: vec![(workspaces(), tabs)],
            ..content()
        }
    }

    /// Where the tabs are and what's beside them, if they're there.
    fn the_tabs(places: &Places) -> TabPlaces {
        places.tabs_of(workspaces()).cloned().unwrap_or_default()
    }

    fn content() -> Content {
        Content {
            tabs: vec![(workspaces(), three_tabs())],
            lines: vec![(clock(), LINE)],
            tracks: track(120.0),
            widgets: vec![
                (clock(), None),
                (workspaces(), None),
                (media(), None),
                (network(), Some(200.0)),
                (power(), None),
                (volume(), None),
                (cpu(), None),
                (memory(), None),
                (disk(), None),
            ],
            main: true,
            ..Content::default()
        }
    }

    fn with(text: &str) -> Settings {
        let (settings, ignored) = Settings::read(text);
        assert!(ignored.is_empty(), "{ignored:?}");
        settings
    }

    /// The islands, when all three are there.
    fn three(places: &Places) -> [Span; 3] {
        let all: Vec<_> = places.islands.iter().flatten().copied().collect();
        all.try_into().unwrap()
    }

    fn items(places: &Places) -> Vec<Item> {
        places.items.iter().map(|placed| placed.item).collect()
    }

    #[test]
    fn islands_sit_together_in_the_middle() {
        for style in tabs::Style::ALL {
            let content = with_tabs(TabsSize {
                style: *style,
                ..three_tabs()
            });
            let places = places(&Settings::default(), 2560.0, &content);
            let [first, second, third] = three(&places);
            assert_eq!((second.x - first.end(), third.x - second.end()), (9.0, 9.0));
            assert!((first.x + third.end() - 2560.0).abs() <= 1.0);
        }
    }

    #[test]
    fn items_stay_inside_their_island_in_order() {
        let settings = with(
            r#"{"sections":{"disk":true,"keyboard":true,"tray":true},"arrangement":{"left":["cpu","media"],"middle":["network","clock"]}}"#,
        );
        let places = places(
            &settings,
            2560.0,
            &Content {
                rings: vec![(Item::named("limits").unwrap(), 2)],
                widgets: crate::widget::ALL
                    .iter()
                    .filter_map(|spec| {
                        Some((
                            Item::named(spec.name)?,
                            (![
                                "workspaces",
                                "media",
                                "hue",
                                "power",
                                "cpu",
                                "memory",
                                "disk",
                                "battery",
                            ]
                            .contains(&spec.name))
                            .then_some(40.0),
                        ))
                    })
                    .collect(),
                icons: vec![(Item::named("tray").unwrap(), 2)],
                ..with_tabs(TabsSize {
                    map: Some(16.0 / 9.0),
                    ..three_tabs()
                })
            },
        );
        // Each that has something to show here. Others are not this test's to count.
        for item in [
            workspaces(),
            clock(),
            media(),
            volume(),
            network(),
            cpu(),
            memory(),
            disk(),
            battery(),
            Item::named("weather").unwrap(),
            Item::named("keyboard").unwrap(),
            Item::named("tray").unwrap(),
            Item::named("limits").unwrap(),
            power(),
            Item::Gear,
        ] {
            assert!(places.item(item).is_some(), "{item:?}");
        }
        for (number, island) in places.islands.iter().enumerate() {
            let mut end = 0.0;
            for placed in places.items.iter().filter(|placed| placed.island == number) {
                assert!(placed.span.x > end, "{:?}", placed.item);
                end = placed.span.end();
            }
            assert!(end < island.unwrap().width);
        }
    }

    #[test]
    fn sections_give_way_in_order_until_the_rest_fits() {
        let mut before = Item::all().len();
        for width in (400..2000).rev().step_by(50) {
            let places = places(&Settings::default(), width as f32, &content());
            let shown = items(&places);
            assert!(shown.len() <= before, "something came back at {width}");
            before = shown.len();
            assert!(shown.contains(&clock()) && shown.contains(&workspaces()));
            // Whatever went before media goes before it at every width.
            assert!(shown.contains(&media()) || !shown.contains(&network()));
        }
        let narrow = places(&Settings::default(), 400.0, &content());
        assert_eq!(items(&narrow), [workspaces(), clock(), Item::Gear]);
    }

    #[test]
    fn what_runs_is_beside_a_line() {
        let settings = Settings::default();
        let line = |pill, bar| {
            let places = places(&settings, bar, &with_line(LineSize { pill, ..LINE }));
            (places.item(clock()).unwrap().span.width, the_line(&places))
        };
        let (bare, places) = line(None, 2560.0);
        assert_eq!(places.pill, None);
        let (wide, places) = line(Some(99.0), 2560.0);
        let pill = places.pill.unwrap();
        assert!(pill.x > places.text.end() && pill.width == 99.0);
        assert!((wide - pill.end()).abs() < 0.01 && wide > bare + 99.0);
        // The words stay when there's no room.
        assert_eq!(line(Some(99.0), 400.0).1.pill, None);
    }

    #[test]
    fn signs_beside_a_line_always_stay() {
        let settings = Settings::default();
        let line = |signs, bar| {
            let line = LineSize {
                signs,
                pill: Some(99.0),
                ..LINE
            };
            the_line(&places(&settings, bar, &with_line(line)))
        };
        assert_eq!(line(0, 2560.0).signs, None);
        let one = line(1, 2560.0);
        let (signs, pill) = (one.signs.unwrap(), one.pill.unwrap());
        assert!(signs.x > one.text.end() && pill.x > signs.end());
        assert!(line(2, 2560.0).signs.unwrap().width > signs.width);
        let narrow = line(2, 400.0);
        assert!(narrow.signs.is_some() && narrow.pill.is_none());
    }

    #[test]
    fn built_in_sections_give_way_as_they_always_have() {
        let names = ["limits", "network", "memory", "cpu", "battery", "weather"];
        let order: Vec<_> = GIVES_WAY
            .iter()
            .filter_map(|step| match step {
                Step::Hide(item) => names.iter().find(|name| **name == item.name()),
                _ => None,
            })
            .collect();
        assert_eq!(order, names.iter().collect::<Vec<_>>());
    }

    #[test]
    fn one_can_give_way_right_before_a_section() {
        let at = |item| GIVES_WAY.iter().position(|step| *step == Step::Hide(item));
        assert_eq!(at(volume()).unwrap() + 1, at(media()).unwrap());
        assert!(GIVES_WAY[at(volume()).unwrap() - 1] == Step::Icons);
    }

    #[test]
    fn what_this_pc_does_not_have_is_not_shown() {
        let none = Content {
            widgets: vec![(clock(), None)],
            tracks: Vec::new(),
            ..content()
        };
        let shown = items(&places(
            &with(
                r#"{"sections":{"battery":true,"volume":true,"media":true,"weather":true,"keyboard":true}}"#,
            ),
            2560.0,
            &none,
        ));
        assert!(
            !shown.iter().any(|item| *item == media()
                || ["volume", "battery", "weather", "keyboard"].contains(&item.name())),
            "{shown:?}"
        );
    }

    #[test]
    fn small_pictures_have_a_button_for_the_rest_after_them() {
        let settings = with(r#"{"sections":{"tray":"auto"}}"#);
        let tray = Item::named("tray").unwrap();
        let shown = |pins: Option<usize>, through, width| {
            let content = Content {
                icons: pins.map(|pins| (tray, pins)).into_iter().collect(),
                widgets: content()
                    .widgets
                    .into_iter()
                    .chain(pins.map(|_| (tray, None)))
                    .collect(),
                through,
                ..content()
            };
            places(&settings, width, &content)
        };
        let there = |places: &Places| items(places).contains(&tray);
        let all = shown(Some(3), false, 2560.0);
        assert!(there(&all) && all.icons_of(tray).unwrap().pins.len() == 3);
        let placed = all.item(tray).unwrap();
        let start = all.islands[placed.island].unwrap().x + placed.span.x;
        let hit = |span: Span| all.hit(start + span.x + span.width / 2.0, None);
        for (at, pin) in all.icons_of(tray).unwrap().pins.iter().enumerate() {
            assert_eq!(hit(*pin), Some(Hit::Icon(tray, at)));
        }
        let more = all.icons_of(tray).unwrap().more.unwrap();
        assert_eq!(hit(more), Some(Hit::Item(tray)));
        assert!((more.end() - placed.span.width).abs() < 0.01);
        // Nobody can open the rest then, but the pins still say something.
        let through = shown(Some(1), true, 2560.0);
        assert!(there(&through) && through.icons_of(tray).unwrap().more.is_none());
        assert!(!there(&shown(Some(0), true, 2560.0)) && there(&shown(Some(0), false, 2560.0)));
        assert!(!there(&shown(None, false, 2560.0)) && !there(&shown(Some(3), false, 700.0)));
        let off = places(
            &with("{}"),
            2560.0,
            &Content {
                icons: vec![(tray, 3)],
                widgets: vec![(tray, None)],
                ..content()
            },
        );
        assert!(!there(&off));
    }

    #[test]
    fn the_power_button_goes_while_clicks_go_through() {
        let through = Content {
            through: true,
            ..content()
        };
        for show in [r#""auto""#, "true"] {
            let settings = with(&format!(r#"{{"sections":{{"power":{show}}}}}"#));
            let shown = |content| items(&places(&settings, 2560.0, content)).contains(&power());
            let usual = content();
            assert!(shown(&usual) && !shown(&through), "{show}");
        }
    }

    #[test]
    fn a_warning_has_its_own_place() {
        let both = Content {
            through: true,
            warning: true,
            ..with_tabs(TabsSize {
                notes: vec![STAYS],
                ..TabsSize::default()
            })
        };
        let placed = places(&with("{}"), 2560.0, &both);
        let (number, warning) = placed.warning.unwrap();
        let island = placed.islands[number].unwrap();
        assert!(warning.end() < island.width);
        assert_eq!(
            placed.hit(island.x + warning.x + 2.0, None),
            Some(Hit::Warning)
        );
        let sign = placed.item(workspaces()).unwrap();
        assert_ne!((sign.island, sign.span.x), (number, warning.x));
        let on_the_sign = placed.islands[sign.island].unwrap().x + sign.span.x + 2.0;
        assert_eq!(placed.hit(on_the_sign, None), Some(Hit::Item(workspaces())));
        assert_eq!(places(&with("{}"), 2560.0, &content()).warning, None);
    }

    #[test]
    fn other_monitors_go_without_what_is_for_the_main_one() {
        let other = Content {
            main: false,
            ..content()
        };
        let shown = |text: &str| items(&places(&with(text), 1920.0, &other));
        assert_eq!(
            shown("{}"),
            [workspaces(), clock(), cpu(), memory(), power(), Item::Gear]
        );
        // Even one that's always there.
        assert!(!shown(r#"{"sections":{"media":true}}"#).contains(&media()));
        let all = shown(r#"{"bar":{"primaryMonitorOnly":[]}}"#);
        assert_eq!(all, items(&places(&with("{}"), 1920.0, &content())));
        let none = r#"{"bar":{"primaryMonitorOnly":["clock","cpu","memory","media","volume","network","power"]}}"#;
        assert_eq!(shown(none), [workspaces(), Item::Gear]);
    }

    #[test]
    fn the_clock_and_the_music_can_be_one_piece() {
        let made = |group: &str, on: bool| {
            let volume = if group.contains("volume") {
                ""
            } else {
                r#","volume""#
            };
            let text = format!(
                r#"{{"media":{{"joinClock":{on}}},"arrangement":{{"left":null,"middle":[{group}],"right":[["workspaces","network","cpu","memory","disk","battery","weather","keyboard","tray","limits","power","gear"{volume}]]}}}}"#
            );
            let settings = with(&text);
            (
                !settings.pairs().is_empty(),
                places(&settings, 2560.0, &content()),
            )
        };
        for (group, first) in [
            (r#"["clock","media"]"#, true),
            (r#"["media","clock"]"#, false),
        ] {
            let (can, apart) = made(group, false);
            let (_, joined) = made(group, true);
            let [one, two] = [&apart, &joined].map(|places| the_track(places));
            assert!(can && one.joined.is_none() && two.joined == Some(first));
            // It's behind all of the island, which got a little narrower.
            let island = joined.islands[0].unwrap();
            let music = joined.item(media()).unwrap().span;
            let flare = Settings::default().flare();
            assert!(joined.curves[0][0] && (music.x + two.cover.x + flare).abs() < 0.01);
            let sides = joined.curves[0].map(|curve| if curve { flare } else { 0.0 });
            let far = two.cover.width - island.width - sides[0] - sides[1];
            // An island is whole pixels wide.
            assert!(far.abs() <= 1.0, "{far}");
            assert!(two.ends == [true; 2] && island.width < apart.islands[0].unwrap().width);
            // Each still takes its own clicks.
            let time = joined.item(clock()).unwrap().span;
            let at = island.x + time.x + time.width / 2.0;
            assert_eq!(joined.hit(at, None), Some(Hit::Item(clock())));
        }
        // Something else beside them ends it there, and something between them keeps them apart.
        let (_, three) = made(r#"["volume","clock","media"]"#, true);
        assert_eq!(the_track(&three).ends[0], false);
        let (can, apart) = made(r#"["clock","volume","media"]"#, true);
        assert!(!can && the_track(&apart).joined.is_none());
        let ends = |art, free| {
            let stops = joined_stops(art, 0.05, free, 0.2);
            assert!(stops.windows(2).all(|pair| pair[0].0 <= pair[1].0));
            // Nowhere does it stop at once.
            assert!(
                stops
                    .windows(2)
                    .all(|pair| (pair[0].1 - pair[1].1).abs() < 0.2)
            );
            assert!(stops.iter().any(|stop| stop.1 > 0.9));
            [stops[0].1, stops[stops.len() - 1].1]
        };
        assert_eq!(ends(Cover::Left, [true; 2]), [1.0, 0.0]);
        assert_eq!(ends(Cover::Right, [true; 2]), [0.0, 1.0]);
        assert_eq!(ends(Cover::Center, [true; 2]), [0.0, 0.0]);
        assert_eq!(ends(Cover::Full, [true; 2]), [1.0, 1.0]);
        // Beside something else it's gone there, whichever way it fades.
        for art in [Cover::Left, Cover::Right, Cover::Center, Cover::Full] {
            assert_eq!(ends(art, [false; 2]), [0.0, 0.0]);
        }
        assert_eq!(ends(Cover::Full, [false, true]), [0.0, 1.0]);
    }

    #[test]
    fn a_cover_reaches_to_free_ends_only() {
        let cover = |arrangement: &str| {
            let places = places(
                &with(&format!(r#"{{"arrangement":{arrangement}}}"#)),
                2560.0,
                &content(),
            );
            (
                the_track(&places).cover,
                places.item(media()).unwrap().span.width,
            )
        };
        let (last, width) = cover(r#"{"middle":["clock","media"]}"#);
        let into_gap = |by: f32| by > 0.0 && by < 10.0;
        assert!(into_gap(-last.x) && last.end() > width + 10.0);
        let (first, width) = cover(r#"{"middle":["media","clock"]}"#);
        assert!(first.x < -10.0 && into_gap(first.end() - width));
        let (between, width) = cover(r#"{"middle":["clock","media","cpu"]}"#);
        assert!(into_gap(-between.x) && into_gap(between.end() - width));
    }

    /// With every piece there can be beside the tabs, the sign that stays among them if `stays`.
    fn all_beside(stays: bool) -> TabsSize {
        let mut notes = vec![SIGN, words(40.0)];
        if stays {
            notes.insert(0, STAYS);
        }
        TabsSize {
            map: Some(16.0 / 9.0),
            notes,
            windows: 2,
            ..three_tabs()
        }
    }

    #[test]
    fn what_is_beside_the_tabs_comes_after_them() {
        let all = with_tabs(all_beside(true));
        let there = places(&Settings::default(), 2560.0, &all);
        let row = the_tabs(&there);
        let mut spans = row.tabs.clone();
        spans.extend(row.map);
        spans.extend(row.notes.iter().map(|note| note.unwrap()));
        spans.extend(&row.windows);
        assert_eq!(spans.len(), 3 + 1 + 3 + 2);
        assert!(
            spans.windows(2).all(|pair| pair[0].end() < pair[1].x),
            "{row:?}"
        );
        let placed = there.item(workspaces()).unwrap();
        assert_eq!(placed.span.width, spans.last().unwrap().end());
        let on = |span: Span| {
            let island = there.islands[placed.island].unwrap();
            there.hit(island.x + placed.span.x + span.x + span.width / 2.0, None)
        };
        assert_eq!(on(row.map.unwrap()), Some(Hit::Map(workspaces())));
        // A sign isn't clicked, but words are.
        assert_eq!(on(row.notes[0].unwrap()), Some(Hit::Item(workspaces())));
        assert_eq!(on(row.notes[1].unwrap()), Some(Hit::Item(workspaces())));
        assert_eq!(on(row.notes[2].unwrap()), Some(Hit::Note(workspaces(), 2)));
        assert_eq!(on(row.windows[1]), Some(Hit::Window(workspaces(), 1)));
        // The map gives way before the row loses icons.
        let narrow = the_tabs(&places(&Settings::default(), 500.0, &all));
        assert!(narrow.map.is_none() && narrow.notes[0].is_some());
    }

    #[test]
    fn a_note_that_stays_goes_only_with_the_hidden_section() {
        let item = workspaces();
        let alone = |places: &Places| {
            let placed = places.item(item).unwrap();
            let row = the_tabs(places);
            let first = Span {
                x: 0.0,
                width: placed.span.width,
            };
            let there: Vec<_> = row.notes.iter().flatten().collect();
            let nothing = row.tabs.is_empty() && row.map.is_none() && row.windows.is_empty();
            placed.span.width > 0.0 && nothing && there == [&first]
        };
        let on = with_tabs(all_beside(true));
        let off = with_tabs(all_beside(false));
        // Hidden, it goes too, on each monitor that hasn't got them.
        let hidden = with(r#"{"sections":{"workspaces":false}}"#);
        let main_only = with(r#"{"bar":{"primaryMonitorOnly":["workspaces"]}}"#);
        let other = Content {
            main: false,
            ..on.clone()
        };
        for (settings, content) in [(&hidden, &on), (&main_only, &other)] {
            let places = places(settings, 2560.0, content);
            assert!(places.item(item).is_none() && places.tabs_of(item).is_none());
        }
        // With nothing else to show it's alone, where the row would be.
        let settings = Settings::default();
        let sign = with_tabs(TabsSize {
            notes: vec![STAYS],
            ..TabsSize::default()
        });
        assert!(alone(&places(&settings, 2560.0, &sign)));
        let without = places(&settings, 2560.0, &with_tabs(TabsSize::default()));
        assert!(without.item(item).is_none());
        // The same without room.
        assert!(!alone(&places(&settings, 2560.0, &on)));
        assert!(alone(&places(&settings, 200.0, &on)));
        assert!(places(&settings, 200.0, &off).item(item).is_none());
    }

    #[test]
    fn without_tabs_what_is_beside_them_stays() {
        let item = workspaces();
        let settings = Settings::default();
        let there = places(
            &settings,
            2560.0,
            &with_tabs(TabsSize {
                tabs: Vec::new(),
                ..all_beside(false)
            }),
        );
        let row = the_tabs(&there);
        assert!(row.tabs.is_empty() && row.windows.len() == 2);
        assert_eq!(row.map.unwrap().x, 0.0);
        // With nothing left it takes no room.
        let quiet = with_tabs(TabsSize::default());
        let there = places(&settings, 2560.0, &quiet);
        assert!(there.item(item).is_none());
        let hidden = with(r#"{"sections":{"workspaces":false}}"#);
        assert_eq!(there.islands, places(&hidden, 2560.0, &quiet).islands);
        // Only the map is on, and it gave way.
        let map = with_tabs(TabsSize {
            map: Some(16.0 / 9.0),
            ..TabsSize::default()
        });
        assert!(the_tabs(&places(&settings, 2560.0, &map)).map.is_some());
        assert!(places(&settings, 200.0, &map).item(item).is_none());
    }

    #[test]
    fn works_with_nothing_but_a_clock() {
        let settings =
            with(r#"{"sections":{"network":false,"cpu":false,"memory":false,"power":false}}"#);
        let places = places(
            &settings,
            1000.0,
            &Content {
                widgets: vec![(clock(), None)],
                lines: vec![(clock(), LINE)],
                ..Content::default()
            },
        );
        assert_eq!((places.islands[0], places.tracks.len()), (None, 0));
        assert_eq!(items(&places), [clock(), Item::Gear]);
        let island = places.islands[1].unwrap();
        let end = places.islands[2].unwrap().end();
        assert!(((island.x + end) / 2.0 - 500.0).abs() <= 1.0);
    }

    #[test]
    fn spread_islands_go_to_the_ends_and_the_middle() {
        let spread = |more: &str| {
            let text = format!(r#"{{"bar":{{{more}}},"arrangement":{ONE_EACH}}}"#);
            places(&with(&text), 2560.0, &content())
        };
        let wide = spread("");
        let [left, middle, right] = three(&wide);
        assert_eq!((left.x, right.end()), (0.0, 2560.0));
        assert!((middle.x + middle.width / 2.0 - 1280.0).abs() <= 1.0);
        assert_eq!(wide.curves, [[false, true], [true, true], [true, false]]);
        assert_eq!(spread(r#""attachSides":false"#).curves, [[true; 2]; 3]);

        let margins = r#""outerMarginLeft":100,"outerMarginRight":20"#;
        let [left, middle, right] = three(&spread(margins));
        assert_eq!((left.x, right.end()), (100.0, 2540.0));
        assert!((middle.x + middle.width / 2.0 - 1280.0).abs() <= 1.0);
        let between = spread(&format!(r#"{margins},"keepMiddleCentered":false"#));
        let middle = between.islands[1].unwrap();
        assert!((middle.x + middle.width / 2.0 - 1320.0).abs() <= 1.0);
    }

    const ONE_EACH: &str = r#"{"left":[["workspaces"]],"middle":[["clock","media"]],"right":[["volume","network","cpu","memory","disk","battery","weather","keyboard","power"]]}"#;
    const AT_THE_LEFT: &str = r#"{"left":[["workspaces"],["clock","media"],["volume","network","cpu"]],"middle":null,"right":null}"#;
    const AT_THE_RIGHT: &str = r#"{"left":null,"middle":null,"right":[["workspaces"],["clock","media"],["volume","network","cpu"]]}"#;
    const TWO_AND_TWO: &str = r#"{"left":[["workspaces"],["clock"]],"middle":null,"right":[["volume","network"],["cpu","memory","media"]]}"#;

    #[test]
    fn a_part_can_have_several_groups_or_none() {
        let with = |arrangement: &str| {
            let text = format!(r#"{{"arrangement":{arrangement}}}"#);
            places(&with(&text), 2560.0, &content())
        };
        let two = with(TWO_AND_TWO);
        let [a, b, c, d]: [Span; 4] = two
            .islands
            .iter()
            .map(|i| i.unwrap())
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        assert_eq!((a.x, b.x - a.end()), (0.0, 9.0));
        assert_eq!((d.end(), d.x - c.end()), (2560.0, 9.0));
        assert!(b.end() < 1000.0 && c.x > 1500.0);
        let ends = [[false, true], [true; 2], [true; 2], [true, false]];
        assert_eq!(two.curves, ends);
        // Several in the center are centered together.
        let center =
            r#"{"left":null,"middle":[["workspaces"],["clock"],["cpu","media"]],"right":null}"#;
        let together = three(&with(center));
        assert!((together[0].x + together[2].end() - 2560.0).abs() <= 1.0);
        // One with only parts that aren't there takes no room, and its neighbour is the one at the side then.
        let gap = r#"{"left":[["disk"],["workspaces"],["limits"],["clock"]],"middle":[["weather"]],"right":[["volume","network","cpu","memory","media","power","gear"],["tray"]]}"#;
        let gaps = with(gap);
        let there: Vec<_> = gaps.islands.iter().map(Option::is_some).collect();
        assert_eq!(there, [false, true, false, true, false, true, false]);
        let [a, b, c] = three(&gaps);
        assert_eq!((a.x, b.x - a.end(), c.end()), (0.0, 9.0, 2560.0));
        assert_eq!([gaps.curves[1][0], gaps.curves[5][1]], [false; 2]);
        assert_eq!(gaps.hit(a.x + 1.0, None), Some(Hit::Item(workspaces())));
        assert_eq!(gaps.island_at(b.x + 1.0), Some(3));
    }

    #[test]
    fn what_is_pinned_is_in_the_center_among_any_groups() {
        let center = |text: &str, item| {
            let places = places(&with(text), 2560.0, &content());
            let placed = places.item(item).unwrap();
            places.islands[placed.island].unwrap().x + placed.span.x + placed.span.width / 2.0
        };
        let several = r#""middle":[["cpu"],["memory","clock"],["media"]]"#;
        for left in [r#"null"#, r#"[["workspaces"]]"#] {
            let text = format!(
                r#"{{"bar":{{"pinToCenter":"clock"}},"arrangement":{{"left":{left},{several}}}}}"#
            );
            assert!((center(&text, clock()) - 1280.0).abs() <= 1.0, "{text}");
        }
        // Not one of another part, or with none in the center.
        let bar = r#""bar":{"pinToCenter":"clock"}"#;
        let text = format!(r#"{{{bar},"arrangement":{TWO_AND_TWO}}}"#);
        assert_eq!(with(&text).pinned(), None);
        assert!(center(&text, clock()) < 700.0);
    }

    #[test]
    fn as_many_groups_as_there_can_be_fit_too() {
        let single: Vec<_> = Item::all().iter().map(|item| vec![*item]).collect();
        let part = |groups: &[Vec<Item>]| serde_json::to_value(groups).unwrap();
        for bar in [
            "",
            r#""attached":true,"pinToCenter":"media""#,
            r#""attached":true,"pinToCenter":"network""#,
            r#""attached":true,"outerMarginRight":40"#,
        ] {
            for (left, middle) in [(0, 0), (4, 3), (0, 11), (11, 0), (5, 1)] {
                let parts = serde_json::json!({
                    "left": part(&single[..left]),
                    "middle": part(&single[left..left + middle]),
                    "right": part(&single[left + middle..]),
                });
                let settings = with(
                    &format!(r#"{{"bar":{{{bar}}},"arrangement":{parts}}}"#).replace("[]", "null"),
                );
                assert_eq!(settings.arrangement.groups(), single);
                let gap = settings.bar.group_gap + 2.0 * settings.flare();
                let mut before = usize::MAX;
                for width in [2560.0, 1920.0, 1536.0, 1080.0, 720.0, 540.0] {
                    let places = places(&settings, width, &content());
                    let islands: Vec<_> = places.islands.iter().flatten().collect();
                    let inside = islands[0].x >= 0.0 && islands.last().unwrap().end() <= width;
                    assert!(inside, "{bar} {left} {middle} at {width}: {islands:?}");
                    let apart = |pair: &[&Span]| pair[1].x - pair[0].end() >= gap - 1.0;
                    assert!(
                        islands.windows(2).all(apart),
                        "{bar} at {width}: {islands:?}"
                    );
                    // One for each section that's there, and less of them the narrower it is.
                    assert_eq!(islands.len(), places.items.len());
                    assert!(islands.len() <= before);
                    before = islands.len();
                    let shown = items(&places);
                    assert!(shown.contains(&clock()) && shown.contains(&workspaces()));
                }
            }
        }
    }

    #[test]
    fn islands_never_overlap_and_stay_on_the_bar() {
        for (bar, arrangement) in [
            ("", ONE_EACH),
            (r#""attached":true,"pinToCenter":"clock""#, ONE_EACH),
            (r#""outerMarginLeft":60,"attachSides":false"#, ONE_EACH),
            (r#""attached":true"#, AT_THE_LEFT),
            ("", AT_THE_RIGHT),
            ("", TWO_AND_TWO),
            (r#""pinToCenter":"media""#, "{}"),
            (r#""attached":true,"pinToCenter":"clock""#, "{}"),
        ] {
            let settings = with(&format!(
                r#"{{"bar":{{{bar}}},"arrangement":{arrangement}}}"#
            ));
            let gap = settings.bar.group_gap + 2.0 * settings.flare();
            for width in (700..2600).step_by(50) {
                let places = places(&settings, width as f32, &content());
                let islands: Vec<_> = places.islands.iter().flatten().collect();
                assert!(islands[0].x >= 0.0, "{bar} at {width}");
                assert!(
                    islands.last().unwrap().end() <= width as f32,
                    "{bar} at {width}"
                );
                for pair in islands.windows(2) {
                    let free = pair[1].x - pair[0].end();
                    assert!(free >= gap - 1.0, "{bar} at {width}: {free}");
                }
            }
        }
    }

    #[test]
    fn islands_can_sit_at_a_side() {
        let at = |arrangement: &str, margin: f32, content: &Content| {
            let bar = format!(r#"{{"outerMarginLeft":{margin}}}"#);
            let text = format!(r#"{{"bar":{bar},"arrangement":{arrangement}}}"#);
            places(&with(&text), 2560.0, content)
        };
        let left = at(AT_THE_LEFT, 5.0, &content());
        let [first, second, _] = three(&left);
        assert_eq!((first.x, second.x - first.end()), (5.0, 9.0));
        assert_eq!(left.curves, [[false, true], [true, true], [true, true]]);
        let right = at(AT_THE_RIGHT, 0.0, &content());
        assert_eq!(right.islands[2].unwrap().end(), 2560.0);
        assert_eq!(right.curves[2], [true, false]);
        // Whichever is the first one there.
        let without = Content {
            ..with_tabs(TabsSize::default())
        };
        let left = at(AT_THE_LEFT, 0.0, &without);
        assert_eq!((left.islands[0], left.curves[1]), (None, [false, true]));
        assert_eq!(left.islands[1].unwrap().x, 0.0);
    }

    #[test]
    fn a_pinned_item_is_in_the_exact_center() {
        let center = |bar: &str, arrangement: &str, item, width: f32| {
            let text = format!(r#"{{"bar":{bar},"arrangement":{arrangement}}}"#);
            let places = places(&with(&text), width, &content());
            let placed = places.item(item).unwrap();
            let island = places.islands[placed.island].unwrap();
            island.x + placed.span.x + placed.span.width / 2.0
        };
        for (bar, arrangement, item) in [
            (r#"{"pinToCenter":"clock"}"#, "{}", clock()),
            (r#"{"pinToCenter":"media"}"#, "{}", media()),
            (r#"{"pinToCenter":"cpu"}"#, "{}", cpu()),
            (r#"{"pinToCenter":"clock"}"#, ONE_EACH, clock()),
        ] {
            let middle = center(bar, arrangement, item, 2560.0);
            assert!((middle - 1280.0).abs() <= 1.0, "{bar}");
        }
        // Not when it's at a side.
        let bar = r#"{"pinToCenter":"clock"}"#;
        assert!(center(bar, AT_THE_LEFT, clock(), 2560.0) < 1000.0);
        let plain = center("{}", ONE_EACH, cpu(), 2560.0);
        let bar = r#"{"pinToCenter":"cpu"}"#;
        assert_eq!(center(bar, ONE_EACH, cpu(), 2560.0), plain);
    }

    /// Whichever of them it's set for, also with the music gone, and each by itself again once they're apart.
    #[test]
    fn what_is_joined_is_in_the_center_as_one() {
        let silent = Content {
            widgets: content()
                .widgets
                .into_iter()
                .filter(|one| one.0 != media())
                .collect(),
            tracks: Vec::new(),
            ..content()
        };
        for order in [r#""clock","media""#, r#""media","clock""#] {
            for pinned in [clock(), media()] {
                let off = |joined: bool, content: &Content| {
                    let text = format!(
                        r#"{{"bar":{{"pinToCenter":{}}},"media":{{"joinClock":{joined}}},"arrangement":{{"left":null,"middle":[["workspaces",{order},"volume"],["network"]],"right":null}}}}"#,
                        serde_json::json!(pinned)
                    );
                    let places = places(&with(&text), 2560.0, content);
                    let spans = [clock(), media()].map(|item| {
                        let placed = places.item(item)?;
                        let island = places.islands[placed.island]?;
                        Some((island.x + placed.span.x, island.x + placed.span.end()))
                    });
                    let there = spans.iter().flatten();
                    let start = there.clone().map(|span| span.0).fold(f32::MAX, f32::min);
                    let end = there.map(|span| span.1).fold(0.0, f32::max);
                    ((start + end) / 2.0 - 1280.0).abs()
                };
                assert!(off(true, &content()) <= 1.0, "{order} {pinned:?}");
                assert!(off(true, &silent) <= 1.0, "{order} {pinned:?}, silent");
                assert!(off(false, &content()) > 20.0, "{order} {pinned:?}, apart");
            }
        }
    }

    /// Not even where the bar begins.
    #[test]
    fn a_group_with_only_hidden_parts_changes_nothing() {
        let both = |own: &str| {
            let text = format!(
                r#"{{"bar":{{"outerMarginLeft":100}},"sections":{{"disk":false}},"arrangement":{{{own}}}}}"#
            );
            let places = places(&with(&text), 2560.0, &content());
            let islands = places.islands.into_iter().zip(places.curves);
            islands
                .filter(|(island, _)| island.is_some())
                .collect::<Vec<_>>()
        };
        let own = both(
            r#""left":[["disk"]],"middle":[["workspaces","clock","media","volume","network","cpu","memory","battery"]],"right":null"#,
        );
        let with_others = both(
            r#""left":null,"middle":[["workspaces","clock","media","volume","network","cpu","memory","disk","battery"]],"right":null"#,
        );
        assert_eq!(own, with_others);
    }

    #[test]
    fn attached_islands_leave_room_for_their_curves() {
        let settings = with(r#"{"bar":{"attached":true},"theme":{"radius":50}}"#);
        assert_eq!((settings.radius(), settings.flare()), (20.0, 20.0));
        let there = places(&settings, 2560.0, &content());
        let [first, second, _] = three(&there);
        assert_eq!(second.x - first.end(), 49.0);
        // A cover fills the curve beside it too.
        let cover = |settings: &Settings| {
            let places = places(settings, 2560.0, &content());
            the_track(&places).cover.width
        };
        assert_eq!(cover(&settings), cover(&Settings::default()) + 20.0);
    }

    #[test]
    fn a_background_reaches_from_end_to_end() {
        let background = |bar: &str| {
            let places = places(&with(&format!(r#"{{"bar":{bar}}}"#)), 1000.0, &content());
            places.background.map(|span| (span.x, span.end()))
        };
        assert_eq!(background("{}"), None);
        // The spaces at the sides are for the islands alone.
        let margins = r#"{"gradient":"top","outerMarginLeft":10,"outerMarginRight":30}"#;
        assert_eq!(background(margins), Some((0.0, 1000.0)));
    }

    #[test]
    fn a_long_title_stops_growing() {
        let width = |title| {
            places(
                &Settings::default(),
                2560.0,
                &Content {
                    tracks: track(title),
                    ..content()
                },
            )
            .islands[1]
                .unwrap()
                .width
        };
        assert_eq!(width(400.0), width(4000.0));
        // Either all of it is there, or so much is missing that it scrolls.
        let rem = Settings::default().theme.font_size;
        let most = 14.0 * rem;
        let grown = |title| width(title) - width(4000.0);
        assert_eq!(grown(most + 0.3), 1.0);
        assert_eq!(grown(most + ALMOST * rem), ALMOST * rem);
        assert_eq!(grown(most + ALMOST * rem + 1.0), 0.0);
        assert!(width(190.0) > width(150.0));
    }

    #[test]
    fn covers_fade_towards_the_right_sides() {
        for art in Cover::ALL {
            let stops = cover_stops(*art, 0.1);
            assert!(
                stops.windows(2).all(|pair| pair[0].0 <= pair[1].0),
                "{art:?}: {stops:?}"
            );
            assert!(
                stops
                    .iter()
                    .all(|(at, alpha)| (0.0..=1.0).contains(at) && (0.0..=1.0).contains(alpha))
            );
        }
        let ends = |art| {
            let stops = cover_stops(art, 0.1);
            (stops[0].1, stops[stops.len() - 1].1)
        };
        assert_eq!(ends(Cover::Left), (1.0, 0.0));
        assert_eq!(ends(Cover::Right), (0.0, 1.0));
        assert_eq!(ends(Cover::Center), (0.0, 0.0));
    }

    #[test]
    fn finds_what_is_under_the_pointer() {
        let places = places(&Settings::default(), 2560.0, &content());
        let parts = the_track(&places);
        let centre = |item: Item, span: Span| {
            let placed = places.item(item).unwrap();
            places.islands[placed.island].unwrap().x + placed.span.x + span.x + span.width / 2.0
        };
        let whole = |item: Item| {
            centre(
                item,
                Span {
                    x: 0.0,
                    ..places.item(item).unwrap().span
                },
            )
        };
        for i in 0..3 {
            assert_eq!(
                places.hit(centre(workspaces(), the_tabs(&places).tabs[i]), None),
                Some(Hit::Tab(workspaces(), i))
            );
        }
        let first = places.islands[0].unwrap();
        assert_eq!(
            places.hit(first.x + 1.0, None),
            Some(Hit::Item(workspaces()))
        );
        assert_eq!(places.hit(first.end() + 2.0, None), None);
        for item in [clock(), volume(), network(), cpu(), memory()] {
            assert_eq!(places.hit(whole(item), None), Some(Hit::Item(item)));
        }
        assert_eq!(
            places.hit(centre(media(), parts.rest.equalizer.unwrap()), None),
            Some(Hit::Control(media(), Control::Play))
        );
        assert_eq!(
            places.hit(
                centre(media(), parts.hovered.controls[0].unwrap()),
                Some(media())
            ),
            Some(Hit::Control(media(), Control::Previous))
        );
        assert_eq!(
            places.hit(
                centre(media(), parts.hovered.controls[2].unwrap()),
                Some(media())
            ),
            Some(Hit::Control(media(), Control::Next))
        );
        assert_eq!(
            places.hit(centre(media(), parts.hovered.controls[0].unwrap()), None),
            Some(Hit::Item(media()))
        );
        assert_eq!(
            places.hit(places.islands[2].unwrap().end() - 1.0, None),
            Some(Hit::Item(Item::Gear))
        );
        assert_eq!(places.hit(-5.0, None), None);
    }

    #[test]
    fn things_get_shorter_before_sections_go() {
        let many = Content {
            tracks: track(400.0),
            ..with_tabs(TabsSize {
                style: tabs::Style::Keys,
                tabs: vec![(8.0, true); 5],
                windows: 9,
                ..TabsSize::default()
            })
        };
        // The power button goes before the title gets short, as in neosoft.
        let text = r#"{"sections":{"power":false}}"#;
        let settings = with(text);
        let wide = places(&settings, 2560.0, &many);
        assert!(
            the_line(&wide).long
                && the_tabs(&wide).windows.len() == 9
                && the_tabs(&wide).more.is_none()
        );
        // How much is left of each at every width, which only ever gets less.
        let mut before = [f32::MAX; 5];
        let mut order = Vec::new();
        for width in (500..2000).rev().step_by(10) {
            let places = places(&settings, width as f32, &many);
            let title = places
                .track(media())
                .map_or(0.0, |media| media.rest.title.width);
            let now = [
                f32::from(u8::from(the_line(&places).long)),
                the_tabs(&places).tabs[0].width,
                title,
                places.items.len() as f32,
                the_tabs(&places).windows.len() as f32,
            ];
            for (index, (now, before)) in now.iter().zip(before).enumerate() {
                assert!(*now <= before, "{index} came back at {width}");
                if *now < before && before != f32::MAX && !order.contains(&index) {
                    order.push(index);
                }
            }
            before = now;
        }
        assert_eq!(order, [0, 1, 2, 3, 4]);
        assert_eq!(before[4], 3.0);
    }

    #[test]
    fn a_line_gets_shorter_when_it_was_told_to() {
        let long = |keeps, width: f32| {
            let places = places(
                &Settings::default(),
                width,
                &with_line(LineSize { keeps, ..LINE }),
            );
            (the_line(&places).long, places.items.len())
        };
        let ways = |width| {
            [Keeps::Always, Keeps::Never, Keeps::Auto, Keeps::Preferred].map(|one| long(one, width))
        };
        assert_eq!(
            ways(2560.0).map(|(long, _)| long),
            [true, false, true, true]
        );
        // At a width where not everything fits, the preferred one stays instead of a section.
        let tight = (400..2000)
            .rev()
            .step_by(10)
            .map(|width| ways(width as f32));
        let [always, _, auto, preferred] = tight
            .into_iter()
            .find(|[_, _, auto, preferred]| auto.1 > preferred.1)
            .unwrap();
        assert!(!auto.0 && preferred.0 && always == preferred);
        let narrow = ways(280.0).map(|(long, _)| long);
        assert_eq!(narrow, [true, false, false, false]);
    }

    #[test]
    fn tabs_can_be_narrow_always_or_never() {
        let width = |thin: Option<bool>, width: f32| {
            let content = with_tabs(TabsSize {
                style: tabs::Style::Solid,
                thin,
                ..three_tabs()
            });
            the_tabs(&places(&Settings::default(), width, &content)).tabs[0].width
        };
        let (wide, narrow) = (width(Some(false), 2560.0), width(Some(true), 2560.0));
        assert!(narrow < wide);
        assert_eq!(width(None, 2560.0), wide);
        assert_eq!(width(None, 700.0), narrow);
        assert_eq!(width(Some(false), 700.0), wide);
    }

    #[test]
    fn two_rows_of_tabs_give_way_one_by_one() {
        // Any other widget can have one too.
        let row = TabsSize {
            tabs: vec![(8.0, true); 8],
            ..TabsSize::default()
        };
        let content = Content {
            tabs: vec![(workspaces(), row.clone()), (cpu(), row)],
            ..content()
        };
        let counts = |width: f32| {
            let there = places(&Settings::default(), width, &content);
            [workspaces(), cpu()].map(|item| there.tabs_of(item).map_or(0, |row| row.tabs.len()))
        };
        assert_eq!(counts(2560.0), [8, 8]);
        assert!(
            (400..2560)
                .rev()
                .step_by(20)
                .any(|width| counts(width as f32) == [8, 0])
        );
    }

    #[test]
    fn dots_set_a_line_apart() {
        for (dots, count) in [
            ([false; 2], 0),
            ([true, false], 1),
            ([false, true], 1),
            ([true; 2], 2),
        ] {
            let places = places(
                &Settings::default(),
                2560.0,
                &with_line(LineSize { dots, ..LINE }),
            );
            let line = the_line(&places);
            assert_eq!(line.dots.len(), count);
            assert_eq!(line.text.width, 180.0);
            assert!(
                line.dots
                    .iter()
                    .all(|d| d.end() < line.text.x || d.x > line.text.end())
            );
            let section = places.item(clock()).unwrap().span;
            assert!(line.dots.iter().all(|dot| dot.end() <= section.width));
        }
    }

    #[test]
    fn media_controls_are_where_their_style_has_them() {
        for style in Style::ALL {
            for equalizer in [true, false] {
                let settings = Settings::default();
                let mut content = content();
                let size = &mut content.tracks[0].1;
                (size.style, size.bars) = (*style, equalizer);
                let there = places(&settings, 2560.0, &content);
                let section = there.item(media()).unwrap().span;
                let parts = the_track(&there);
                for one in [&parts.rest, &parts.hovered] {
                    // Nothing overlaps, and the end is the same either way.
                    let mut all: Vec<_> = one.controls.into_iter().flatten().collect();
                    all.extend(one.equalizer);
                    all.extend(one.icon);
                    all.push(one.title);
                    all.sort_by(|a, b| a.x.total_cmp(&b.x));
                    let apart = |pair: &[Span]| pair[0].end() <= pair[1].x + 0.01;
                    assert!(all.windows(2).all(apart), "{style:?}: {all:?}");
                    assert!(all[0].x >= 0.0 && one.title.end() <= section.width + 0.01);
                    // There's always room for how far it is.
                    assert!(one.title.width >= 70.0);
                }
                assert_eq!(parts.rest.title.end(), parts.hovered.title.end());
                let most = if *style == Style::Off { 0 } else { 3 };
                assert_eq!(parts.hovered.controls.iter().flatten().count(), most);
                let resting = parts.rest.controls.iter().flatten().count();
                let shell = parts.shell.map(|shell| shell.width);
                match style {
                    Style::Pill => assert!(resting == 3 && shell.unwrap() < section.width),
                    Style::Capsule => assert!(resting == 3 && shell == Some(section.width)),
                    Style::Tucked => assert!(resting == 1 && shell.is_none()),
                    Style::Modern => assert!(resting == 0 && shell.is_none()),
                    Style::Off => {
                        assert!(resting == 0 && shell.is_none() && parts.rest == parts.hovered);
                        let start = there.islands[1].unwrap().x + section.x;
                        let at = |x: f32| there.hit(start + x, Some(media()));
                        assert_eq!(at(2.0), Some(Hit::Item(media())));
                        assert_eq!(at(parts.rest.title.x + 5.0), Some(Hit::Item(media())));
                    }
                }
                // What's under the pointer at rest is still there once it has been noticed.
                let x = there.islands[1].unwrap().x + section.x;
                if let Some(play) = parts.rest.controls[1] {
                    let at = x + play.x + play.width / 2.0;
                    assert_eq!(
                        there.hit(at, None),
                        Some(Hit::Control(media(), Control::Play))
                    );
                    assert_eq!(
                        there.hit(at, Some(media())),
                        Some(Hit::Control(media(), Control::Play))
                    );
                }
                // Clicks go through, so there's nothing to skip with.
                let through = Content {
                    through: true,
                    ..content
                };
                let quiet = the_track(&places(&settings, 2560.0, &through)).rest;
                assert!(quiet.controls[0].is_none() && quiet.controls[2].is_none());
            }
        }
    }
}
