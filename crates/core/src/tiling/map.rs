//! The small map of a workspace's windows on the bar, and the flyout that picks its layout.

use super::{
    Layout, Tiling,
    layouts::{Size, areas, sample},
};
use crate::{
    flyout::{Act, Ink, Look, Part, Role, Sheet, Sign, Slide},
    glaze::{Node, Split, Workspace},
    lay::{Column, NEAR, PAD, SMALL, TITLE, aligned, bold, part, press, text},
    panel::Rect,
};

/// Left, top, width and height, as shares of the whole or in pixels.
pub type Area = [f32; 4];

/// The most the map takes of the bar, by the font size: across and down.
const MOST: (f32, f32) = (2.2, 1.6);
/// An upright monitor gets a little more height, or its map would be too thin to read.
const TALL: f32 = 1.75;
/// What's left free at both sides of it in its section.
const AROUND: f32 = 0.35;

/// How big the map of a monitor of this shape is.
pub fn size(rem: f32, ratio: f32) -> (f32, f32) {
    let ratio = if ratio > 0.0 { ratio } else { 16.0 / 9.0 };
    let tall = if ratio < 1.0 { TALL } else { MOST.1 };
    let width = (MOST.0 * rem).min(tall * rem * ratio);
    (width, width / ratio)
}

/// How wide its section is.
pub fn width(rem: f32, ratio: f32) -> f32 {
    size(rem, ratio).0 + 2.0 * AROUND * rem
}

/// Where each window is drawn on a map of this size, in whole pixels. The gap goes between neighbours, and only as far as
/// leaves every window at least a pixel, however many there are.
pub fn place(areas: &[Area], (width, height): (f32, f32), gap: f32) -> Vec<Area> {
    let along = |from: f32, share: f32, whole: f32| {
        let whole = whole.round().max(1.0);
        let (start, end) = (
            (from * whole).round(),
            ((from + share) * whole).round().min(whole),
        );
        // One at the end of the map needs no gap after it.
        let after = if end < whole { gap.round() } else { 0.0 };
        let long = (end - start - after).max(1.0);
        (start.clamp(0.0, whole - long), long)
    };
    areas
        .iter()
        .map(|&[x, y, wide, tall]| {
            let (x, wide) = along(x, wide, width);
            let (y, tall) = along(y, tall, height);
            [x, y, wide, tall]
        })
        .collect()
}

/// The window that had the focus last, also in a workspace that doesn't have it.
pub fn focused(split: &Split) -> Option<&str> {
    fn marked(split: &Split) -> Option<&str> {
        split.children.iter().find_map(|child| match child {
            Node::Window(tile) => tile.has_focus.then_some(tile.id.as_str()),
            Node::Split(split) => marked(split),
        })
    }
    fn last(split: &Split) -> Option<&str> {
        let id = |node: &Node| match node {
            Node::Window(tile) => tile.id.clone(),
            Node::Split(split) => split.id.clone(),
        };
        let first = split.focus_order.iter();
        let ordered = first.filter_map(|wanted| split.children.iter().find(|c| id(c) == *wanted));
        ordered
            .chain(&split.children)
            .find_map(|child| match child {
                Node::Window(tile) => Some(tile.id.as_str()),
                Node::Split(split) => last(split),
            })
    }
    marked(split).or_else(|| last(split))
}

/// A layout with a few made-up windows, as shares. Nothing for `Off`.
pub fn preview(tiling: &Tiling, layout: Layout, size: Size) -> Vec<Area> {
    let plan = sample(layout, &tiling.options(), size);
    let areas = plan.iter().flat_map(|plan| plan.areas());
    areas
        .map(|a| [a.x, a.y, a.width, a.height].map(|n| n as f32))
        .collect()
}

/// What the map on the bar shows.
#[derive(Clone, Debug, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct Map {
    /// Each window by its id, or a made-up one for an empty workspace.
    pub windows: Vec<(String, Area)>,
    pub focused: Option<String>,
    /// The workspace has nothing tiled, and these are what its layout would look like.
    pub empty: bool,
    /// Tiling is off, on this workspace or everywhere.
    pub off: bool,
}

/// `tiling` is what holds for this workspace, and `on` whether there's any tiling at all.
pub fn map(workspace: &Workspace, tiling: &Tiling, on: bool, size: Size) -> Map {
    let off = !on || tiling.layout == Layout::Off;
    let windows: Vec<_> = areas(workspace)
        .into_iter()
        .map(|a| (a.window, [a.x, a.y, a.width, a.height].map(|n| n as f32)))
        .collect();
    if windows.is_empty() {
        let shown = match tiling.layout {
            Layout::Off => Layout::Columns,
            layout => layout,
        };
        let made_up = preview(tiling, shown, size).into_iter().enumerate();
        return Map {
            windows: made_up.map(|(at, a)| (format!("sample {at}"), a)).collect(),
            focused: None,
            empty: true,
            off,
        };
    }
    Map {
        windows,
        focused: focused(&workspace.tree).map(str::to_owned),
        empty: false,
        off,
    }
}

/// How things are, for the flyout.
pub struct Now<'a> {
    pub rem: f32,
    /// What the workspace is called.
    pub label: &'a str,
    /// What holds for it, or would if auto tiling were on.
    pub tiling: &'a Tiling,
    pub on: bool,
    /// The shape of its monitor.
    pub size: Size,
    pub paused: bool,
    /// Whether windows were moved by hand, so that they wait for a reset.
    pub by_hand: bool,
    /// Whether it has settings of its own.
    pub own: bool,
    /// The share of the master window while its slider is dragged.
    pub dragged: Option<f32>,
}

const BUTTON: f32 = 2.3;
const COLUMNS: usize = 4;
/// Of a tile and what's around its picture, by the font size.
const TILE: f32 = 4.2;
const MARGIN: f32 = 0.7;

fn button(
    id: &str,
    rect: Rect,
    sign: Option<Sign>,
    label: &str,
    name: &str,
    lit: bool,
    role: Role,
    act: Act,
) -> Part {
    let look = Look::Button {
        sign,
        label: label.into(),
        lit: lit.then_some(Ink::Accent),
    };
    Part {
        name: name.into(),
        role,
        act: Some(act),
        ..part(id, rect, look)
    }
}

/// What's there while there's no workspace to pick one for.
pub fn unreachable(rem: f32) -> Sheet {
    let mut column = Column::new(rem);
    column.nothing(Sign::Screen, "GlazeWM can't be reached");
    column.end()
}

pub fn sheet(now: &Now) -> Sheet {
    let rem = now.rem;
    // While it's off, none of them is in use.
    let current = if now.on {
        now.tiling.layout
    } else {
        Layout::Off
    };
    let title_said = if now.on {
        current.name()
    } else {
        "Auto tiling is off"
    };
    let mut column = Column::new(rem);

    let line = column.tile(1.8 * rem, NEAR);
    let (x, wide) = (line.x + 0.25 * rem, line.width - 0.5 * rem);
    let title = Rect::new(x, line.y, 0.55 * wide, line.height);
    column.put(Part {
        name: format!("Layout: {title_said}"),
        role: Role::Text,
        ..part("layout", title, bold(title_said, TITLE * rem, Ink::Text))
    });
    let label = Rect::new(title.end(), line.y, wide - title.width, line.height);
    let look = aligned(text(now.label, SMALL * rem, Ink::Quiet), false, 1.0);
    column.put(Part {
        name: now.label.into(),
        role: Role::Text,
        ..part("where", label, look)
    });

    let between = NEAR * rem;
    for row in Layout::real().chunks(COLUMNS) {
        let whole = column.tile(TILE * rem, NEAR);
        let wide = (whole.width - between * (COLUMNS as f32 - 1.0)) / COLUMNS as f32;
        for (at, layout) in row.iter().enumerate() {
            let tile = Rect::new(
                whole.x + at as f32 * (wide + between),
                whole.y,
                wide,
                whole.height,
            );
            let on = *layout == current;
            let name = layout.name();
            column.put(part(&format!("{name} tile"), tile, Look::Tile { lit: on }));
            // As big as fits, in the shape of the monitor.
            let most = (
                tile.width - 2.0 * MARGIN * rem,
                tile.height - 2.0 * MARGIN * rem,
            );
            let ratio = (now.size.width / now.size.height.max(1.0)) as f32;
            let width = most.0.min(most.1 * ratio);
            let height = width / ratio;
            let picture = Rect::new(
                tile.x + (tile.width - width) / 2.0,
                tile.y + (tile.height - height) / 2.0,
                width,
                height,
            );
            let look = Look::Preview {
                areas: preview(now.tiling, *layout, now.size),
                ink: if on { Ink::Accent } else { Ink::Text },
            };
            column.put(part(&format!("{name} picture"), picture, look));
            column.put(press(
                name,
                tile,
                tile,
                rem,
                name.into(),
                Role::Choice(on),
                Act::Layout(*layout),
            ));
        }
    }

    if current.has_master() {
        let tile = column.tile(3.9 * rem, NEAR);
        column.put(part("master tile", tile, Look::Tile { lit: false }));
        let (x, wide) = (tile.x + PAD * rem, tile.width - 2.0 * PAD * rem);
        let value = now
            .dragged
            .unwrap_or(now.tiling.master.size)
            .clamp(10.0, 90.0);
        let said = format!("{value:.0}%");
        let line = Rect::new(x, tile.y + 0.4 * rem, wide, 1.4 * rem);
        column.put(part(
            "master label",
            line,
            text("Master size", SMALL * rem, Ink::Quiet),
        ));
        column.put(part(
            "master value",
            line,
            aligned(text(&said, SMALL * rem, Ink::Text), true, 1.0),
        ));
        let rect = Rect::new(x, line.bottom() + 0.35 * rem, wide, 1.3 * rem);
        let look = Look::Bar {
            off: false,
            numbered: false,
        };
        column.put(Part {
            name: "Master size".into(),
            role: Role::Slider(Slide {
                value,
                end: 100.0,
                step: 5.0,
                page: 10.0,
                said,
                still: false,
            }),
            act: Some(Act::MasterSize),
            ..part("master size", rect, look)
        });
    }

    let note = match (now.paused, now.by_hand) {
        _ if !now.on => Some("Picking a layout turns it on"),
        (true, _) => Some("GlazeWM is paused, so nothing moves"),
        (false, true) => Some("Windows were moved by hand"),
        _ => None,
    };
    if let Some(note) = note {
        let tile = column.tile(1.6 * rem, NEAR);
        let rect = Rect::new(tile.x + 0.25 * rem, tile.y, tile.width, tile.height);
        column.put(Part {
            name: note.into(),
            role: Role::Text,
            ..part("note", rect, text(note, SMALL * rem, Ink::Quiet))
        });
    }

    let on = current != Layout::Off;
    let row = column.tile(BUTTON * rem, NEAR);
    let mut buttons = vec![if now.on {
        (
            "tile here",
            if on { "Tiling on" } else { "Tiling off" },
            "Auto tiling on this workspace",
            on,
            Role::Toggle(on),
            Act::TileHere(!on),
        )
    } else {
        (
            "turn on",
            "Turn it on",
            "Turn auto tiling on",
            true,
            Role::Button,
            Act::Tiling,
        )
    }];
    if current.is_fixed() {
        buttons.push((
            "reset",
            "Reset",
            "Reset windows",
            now.by_hand,
            Role::Button,
            Act::ResetWindows,
        ));
    }
    if now.on && now.own {
        buttons.push((
            "default",
            "Use default",
            "Use the default layout",
            false,
            Role::Button,
            Act::UseDefault,
        ));
    }
    buttons.push((
        "settings",
        "Settings",
        "Tiling settings",
        false,
        Role::Button,
        Act::TilingSettings,
    ));
    let count = buttons.len() as f32;
    let wide = (row.width - between * (count - 1.0)) / count;
    for (at, (id, label, name, lit, role, act)) in buttons.into_iter().enumerate() {
        let rect = Rect::new(
            row.x + at as f32 * (wide + between),
            row.y,
            wide,
            row.height,
        );
        column.put(button(id, rect, None, label, name, lit, role, act));
    }
    column.end()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glaze::{Direction, Kind, Tile};

    const WIDE: Size = Size {
        width: 1920.0,
        height: 1080.0,
    };

    fn tile(id: &str, share: f64, has_focus: bool) -> Node {
        Node::Window(Tile {
            id: id.into(),
            kind: Kind::Tiling,
            share,
            has_focus,
            ..Tile::default()
        })
    }

    fn workspace(children: Vec<Node>) -> Workspace {
        Workspace {
            tree: Split {
                direction: Some(Direction::Horizontal),
                children,
                ..Split::default()
            },
            ..Workspace::default()
        }
    }

    #[test]
    fn a_map_has_the_shape_of_its_monitor_and_never_takes_much() {
        for (ratio, wide) in [(16.0 / 9.0, 2.2), (1.6, 2.2), (32.0 / 9.0, 2.2)] {
            let (width, height) = size(10.0, ratio);
            assert!((width - wide * 10.0).abs() < 0.01 && (width / height - ratio).abs() < 0.01);
        }
        let (width, height) = size(10.0, 9.0 / 16.0);
        assert!((height - 17.5).abs() < 0.01 && width < 10.0);
        assert_eq!(size(10.0, 0.0), size(10.0, 16.0 / 9.0));
        assert!((super::width(10.0, 2.0) - 29.0).abs() < 0.01);
    }

    #[test]
    fn every_window_is_seen_however_small() {
        let halves = place(
            &[[0.0, 0.0, 0.5, 1.0], [0.5, 0.0, 0.5, 1.0]],
            (30.0, 16.0),
            1.0,
        );
        assert_eq!(halves, [[0.0, 0.0, 14.0, 16.0], [15.0, 0.0, 15.0, 16.0]]);
        for count in [1usize, 7, 25, 60] {
            let share = 1.0 / count as f32;
            let areas: Vec<_> = (0..count)
                .map(|i| [i as f32 * share, 0.0, share, share])
                .collect();
            for [x, y, width, height] in place(&areas, (28.0, 16.0), 1.0) {
                assert!(width >= 1.0 && height >= 1.0, "{count}");
                assert!(x >= 0.0 && y >= 0.0 && x + width <= 28.0 && y + height <= 16.0);
            }
        }
    }

    #[test]
    fn the_focus_is_marked_also_where_the_keyboard_is_not() {
        let mut inner = Split {
            id: "s".into(),
            direction: Some(Direction::Vertical),
            focus_order: vec!["c".into(), "b".into()],
            children: vec![tile("b", 0.5, false), tile("c", 0.5, false)],
            share: 0.5,
        };
        let mut tree = workspace(vec![tile("a", 0.5, false), Node::Split(inner.clone())]);
        tree.tree.focus_order = vec!["s".into(), "a".into()];
        assert_eq!(focused(&tree.tree), Some("c"));
        inner.children[0] = tile("b", 0.5, true);
        tree.tree.children[1] = Node::Split(inner);
        assert_eq!(focused(&tree.tree), Some("b"));
        assert_eq!(focused(&Split::default()), None);
    }

    #[test]
    fn an_empty_workspace_shows_its_layout_and_floating_windows_do_not_count() {
        let tiling = Tiling {
            layout: Layout::Grid,
            ..Tiling::default()
        };
        let empty = map(&workspace(Vec::new()), &tiling, true, WIDE);
        assert!(empty.empty && empty.windows.len() == 4 && empty.focused.is_none());
        let mut floating = tile("f", 1.0, true);
        if let Node::Window(tile) = &mut floating {
            tile.kind = Kind::Floating;
        }
        assert!(map(&workspace(vec![floating]), &tiling, true, WIDE).empty);
        let one = map(&workspace(vec![tile("a", 1.0, true)]), &tiling, true, WIDE);
        assert_eq!(one.windows, [("a".to_owned(), [0.0, 0.0, 1.0, 1.0])]);
        let off = Tiling {
            layout: Layout::Off,
            ..tiling.clone()
        };
        let off = map(&workspace(Vec::new()), &off, true, WIDE);
        assert!(off.off && !off.windows.is_empty());
        // Off everywhere, it's the same windows, and the layout that would be used.
        let windows = [tile("a", 1.0, true)].to_vec();
        let off = map(&workspace(windows), &tiling, false, WIDE);
        assert!(off.off && off.windows == one.windows && off.focused == one.focused);
        let off = map(&workspace(Vec::new()), &tiling, false, WIDE);
        assert!(off.off && off.windows == empty.windows);
    }

    fn now(tiling: &Tiling) -> Now<'_> {
        Now {
            rem: 14.0,
            label: "Workspace 1",
            tiling,
            on: true,
            size: WIDE,
            paused: false,
            by_hand: false,
            own: false,
            dragged: None,
        }
    }

    #[test]
    fn the_flyout_says_what_is_picked_and_what_can_be_done() {
        let tiling = Tiling::default();
        let plain = sheet(&now(&tiling));
        let chosen: Vec<_> = plain
            .parts
            .iter()
            .filter(|part| part.role == Role::Choice(true))
            .map(|part| part.id.as_str())
            .collect();
        assert_eq!(chosen, ["Dwindle"]);
        for layout in Layout::real() {
            let part = plain.find(layout.name()).unwrap();
            assert_eq!(part.act, Some(Act::Layout(*layout)));
            assert_eq!(part.tip(), Some(layout.name()));
        }
        assert_eq!(plain.find("layout").unwrap().name, "Layout: Dwindle");
        assert!(plain.find("reset").is_some() && plain.find("default").is_none());
        assert!(plain.find("master size").is_none() && plain.find("note").is_none());

        let master = Tiling {
            layout: Layout::Master,
            ..Tiling::default()
        };
        let moved = sheet(&Now {
            by_hand: true,
            own: true,
            dragged: Some(70.0),
            ..now(&master)
        });
        assert_eq!(
            moved.find("note").unwrap().name,
            "Windows were moved by hand"
        );
        assert_eq!(
            moved.find("master size").unwrap().slide().unwrap().said,
            "70%"
        );
        assert!(moved.find("default").is_some());
        let paused = sheet(&Now {
            paused: true,
            ..now(&master)
        });
        assert!(paused.find("note").unwrap().name.contains("paused"));

        let off = Tiling {
            layout: Layout::Off,
            ..Tiling::default()
        };
        let off = sheet(&now(&off));
        assert_eq!(
            off.find("tile here").unwrap().act,
            Some(Act::TileHere(true))
        );
        assert!(off.find("reset").is_none());

        // Off everywhere: none is in use, and each can be picked.
        let off = sheet(&Now {
            on: false,
            own: true,
            ..now(&master)
        });
        let choices = |on| {
            let all = off.parts.iter();
            all.filter(|part| part.role == Role::Choice(on)).count()
        };
        assert_eq!((choices(true), choices(false)), (0, Layout::real().len()));
        assert_eq!(off.find("turn on").unwrap().act, Some(Act::Tiling));
        for gone in ["tile here", "reset", "default", "master size"] {
            assert!(off.find(gone).is_none(), "{gone}");
        }
        assert!(off.find("note").unwrap().name.contains("turns it on"));

        let gone = unreachable(14.0);
        assert!(gone.parts.iter().all(|part| part.act.is_none()));
    }
}
