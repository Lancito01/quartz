//! Where windows belong in each layout, as the same nested splits GlazeWM uses. It only goes by their order, the settings and
//! the size of the workspace. From neosoft's `layouts.ts` and `samples.ts` (MIT).

use super::{Axis, Layout, MasterSide, Options};
use crate::glaze::{Kind, Node, Split, Workspace};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Plan<T> {
    One(T),
    Split(PlanSplit<T>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlanSplit<T> {
    pub axis: Axis,
    pub children: Vec<Plan<T>>,
    /// The share each child gets, which make 1 together.
    pub sizes: Vec<f64>,
}

/// Where a window is, as shares of the whole workspace.
#[derive(Clone, Debug, PartialEq)]
pub struct Area<T> {
    pub window: T,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl<T> Plan<T> {
    pub fn map<U>(&self, to: &impl Fn(&T) -> U) -> Plan<U> {
        match self {
            Plan::One(window) => Plan::One(to(window)),
            Plan::Split(split) => Plan::Split(PlanSplit {
                axis: split.axis,
                children: split.children.iter().map(|child| child.map(to)).collect(),
                sizes: split.sizes.clone(),
            }),
        }
    }

    /// From left to right and top to bottom.
    pub fn windows(&self) -> Vec<&T> {
        match self {
            Plan::One(window) => vec![window],
            Plan::Split(split) => split.children.iter().flat_map(Plan::windows).collect(),
        }
    }

    /// Where each window is.
    pub fn areas(&self) -> Vec<Area<&T>> {
        fn fill<'a, T>(plan: &'a Plan<T>, space: [f64; 4], into: &mut Vec<Area<&'a T>>) {
            let [x, y, width, height] = space;
            match plan {
                Plan::One(window) => into.push(Area {
                    window,
                    x,
                    y,
                    width,
                    height,
                }),
                Plan::Split(split) => {
                    let mut start = 0.0;
                    for (child, share) in split.children.iter().zip(&split.sizes) {
                        let part = match split.axis {
                            Axis::Horizontal => [x + start * width, y, share * width, height],
                            Axis::Vertical => [x, y + start * height, width, share * height],
                        };
                        start += share;
                        fill(child, part, into);
                    }
                }
            }
        }
        let mut all = Vec::new();
        fill(self, [0.0, 0.0, 1.0, 1.0], &mut all);
        all
    }
}

/// Where the tiled windows of a workspace are now, by their ids, whatever its layout. For the map.
pub fn areas(workspace: &Workspace) -> Vec<Area<String>> {
    fn plan(split: &Split) -> Option<Plan<String>> {
        let shown = split.children.iter().filter_map(|child| match child {
            Node::Window(tile) if tile.kind == Kind::Tiling => {
                Some((Plan::One(tile.id.clone()), tile.share))
            }
            Node::Window(_) => None,
            Node::Split(split) => Some((plan(split)?, split.share)),
        });
        let (children, sizes): (Vec<_>, Vec<_>) = shown.unzip();
        (!children.is_empty()).then_some(Plan::Split(PlanSplit {
            axis: split.direction.unwrap_or(Axis::Horizontal),
            children,
            sizes,
        }))
    }
    let areas = |plan: Plan<String>| {
        let areas = plan.areas().into_iter().map(|area| Area {
            window: area.window.clone(),
            x: area.x,
            y: area.y,
            width: area.width,
            height: area.height,
        });
        areas.collect()
    };
    plan(&workspace.tree).map(areas).unwrap_or_default()
}

fn is_wide(area: Size) -> bool {
    area.width >= area.height
}

/// The way to split an area, going by its shape.
pub fn split_axis(area: Size, min_ratio: f64) -> Axis {
    if area.width / area.height >= min_ratio {
        Axis::Horizontal
    } else {
        Axis::Vertical
    }
}

fn split(axis: Axis, children: Vec<Plan<usize>>) -> Plan<usize> {
    let sizes = vec![1.0 / children.len() as f64; children.len()];
    sized(axis, children, sizes)
}

fn sized(axis: Axis, mut children: Vec<Plan<usize>>, sizes: Vec<f64>) -> Plan<usize> {
    if children.len() == 1 {
        children.remove(0)
    } else {
        Plan::Split(PlanSplit {
            axis,
            children,
            sizes,
        })
    }
}

fn ones(windows: impl Iterator<Item = usize>) -> Vec<Plan<usize>> {
    windows.map(Plan::One).collect()
}

/// Each window takes its share of what the ones before it left over.
fn dwindle(count: usize, options: &Options, area: Size, spiral: bool) -> Plan<usize> {
    let (by_ratio, ratio) = (options.split_by_ratio, options.min_ratio);
    let mut axis = if by_ratio {
        split_axis(area, ratio)
    } else if is_wide(area) {
        Axis::Horizontal
    } else {
        Axis::Vertical
    };
    // From the outside in, and put together from the inside out.
    let mut levels = Vec::new();
    let (mut first, mut space) = (0, area);
    while first + 1 < count {
        let rest = count - first - 1;
        let divided = |parts: usize| match axis {
            Axis::Horizontal => Size {
                width: space.width / parts as f64,
                ..space
            },
            Axis::Vertical => Size {
                height: space.height / parts as f64,
                ..space
            },
        };
        // What should be split the same way again is divided evenly, so an upright monitor gets a few equal rows.
        let mut parts = 2;
        while by_ratio && parts <= rest && split_axis(divided(parts), ratio) == axis {
            parts += 1;
        }
        levels.push((axis, first..first + parts - 1));
        first += parts - 1;
        space = divided(parts);
        axis = if by_ratio {
            split_axis(space, ratio)
        } else {
            axis.other()
        };
    }
    let mut plan = Plan::One(first);
    for (level, (axis, placed)) in levels.into_iter().enumerate().rev() {
        let mut children = ones(placed);
        children.push(plan);
        // The first two turns go right and down, and the next two back left and up.
        if spiral && level % 4 > 1 {
            children.reverse();
        }
        plan = split(axis, children);
    }
    plan
}

fn master_stack(count: usize, options: &Options, area: Size) -> Plan<usize> {
    let (axis, first) = match options.side {
        MasterSide::Left => (Axis::Horizontal, true),
        MasterSide::Right => (Axis::Horizontal, false),
        MasterSide::Top => (Axis::Vertical, true),
        MasterSide::Bottom => (Axis::Vertical, false),
        MasterSide::Auto if is_wide(area) => (Axis::Horizontal, true),
        MasterSide::Auto => (Axis::Vertical, true),
    };
    let across = axis.other();
    if count <= options.count {
        return split(across, ones(0..count));
    }
    let masters = split(across, ones(0..options.count));
    let stack = split(across, ones(options.count..count));
    let share = options.size;
    if first {
        sized(axis, vec![masters, stack], vec![share, 1.0 - share])
    } else {
        sized(axis, vec![stack, masters], vec![1.0 - share, share])
    }
}

fn centered_master(count: usize, options: &Options, area: Size) -> Plan<usize> {
    let axis = if is_wide(area) {
        Axis::Horizontal
    } else {
        Axis::Vertical
    };
    let across = axis.other();
    if count <= options.count {
        return split(across, ones(0..count));
    }
    let share = options.size;
    let masters = split(across, ones(0..options.count));
    // The end gets the first one, so the master only moves once there's a third.
    let end = split(across, ones((options.count..count).step_by(2)));
    if count == options.count + 1 {
        return sized(axis, vec![masters, end], vec![share, 1.0 - share]);
    }
    let start = split(across, ones((options.count + 1..count).step_by(2)));
    let edge = (1.0 - share) / 2.0;
    sized(axis, vec![start, masters, end], vec![edge, share, edge])
}

/// Rows that fill up from the top, with the last one sharing out what it has.
fn grid(count: usize, area: Size) -> Plan<usize> {
    let root = (count as f64).sqrt();
    let columns = if is_wide(area) {
        root.ceil()
    } else {
        root.floor()
    } as usize;
    let rows = (0..count).step_by(columns);
    let row = |start: usize| split(Axis::Horizontal, ones(start..(start + columns).min(count)));
    split(Axis::Vertical, rows.map(row).collect())
}

/// Where each window belongs, by its place in the order. There has to be at least one. Only for layouts with a shape.
pub fn plan(layout: Layout, count: usize, options: &Options, area: Size) -> Plan<usize> {
    match layout {
        Layout::Dwindle => dwindle(count, options, area, false),
        Layout::Spiral => dwindle(count, options, area, true),
        Layout::Master => master_stack(count, options, area),
        Layout::Center => centered_master(count, options, area),
        Layout::Rows => split(Axis::Vertical, ones(0..count)),
        Layout::Grid => grid(count, area),
        Layout::Columns | Layout::Smart | Layout::Off => split(Axis::Horizontal, ones(0..count)),
    }
}

/// A layout with a few made-up windows, to show what it looks like. Nothing for `Off`.
pub fn sample(layout: Layout, options: &Options, area: Size) -> Option<Plan<usize>> {
    use Axis::*;
    let long = area.width < area.height || area.width >= area.height * 2.0;
    let usual = match layout {
        Layout::Off => return None,
        Layout::Smart => {
            // It has no shape of its own, so this is only one it can end up in.
            let pair = |first| split(Horizontal, ones(first..first + 2));
            let one = Plan::One;
            return Some(if is_wide(area) {
                let left = split(Vertical, vec![one(0), pair(1)]);
                split(Horizontal, vec![left, split(Vertical, ones(3..5))])
            } else {
                split(Vertical, vec![one(0), pair(1), pair(3)])
            });
        }
        Layout::Columns | Layout::Rows => 3,
        Layout::Grid | Layout::Master => 4,
        // Long monitors are drawn small, so more are hard to make out.
        _ if long => 4,
        _ => 5,
    };
    let least = if layout.has_master() {
        options.count + 2
    } else {
        0
    };
    Some(plan(layout, usual.max(least), options, area))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiling::Tiling;

    const WIDE: Size = Size {
        width: 1920.0,
        height: 1080.0,
    };
    const TALL: Size = Size {
        width: 1080.0,
        height: 1920.0,
    };

    /// As text: `|` between things side by side, `/` between those on top of each other.
    fn drawn(plan: &Plan<usize>) -> String {
        match plan {
            Plan::One(window) => window.to_string(),
            Plan::Split(split) => {
                let children: Vec<_> = split.children.iter().map(drawn).collect();
                let sign = if split.axis == Axis::Horizontal {
                    "|"
                } else {
                    "/"
                };
                format!("({})", children.join(sign))
            }
        }
    }

    #[test]
    fn each_layout_has_its_shape() {
        let options = Tiling::default().options();
        let shape = |layout, count, area| drawn(&plan(layout, count, &options, area));
        assert_eq!(shape(Layout::Dwindle, 5, WIDE), "(0|(1/(2|(3/4))))");
        assert_eq!(shape(Layout::Spiral, 5, WIDE), "(0|(1/((4/3)|2)))");
        assert_eq!(shape(Layout::Dwindle, 5, TALL), "(0/1/(2|(3/4)))");
        assert_eq!(shape(Layout::Master, 4, WIDE), "(0|(1/2/3))");
        assert_eq!(shape(Layout::Master, 4, TALL), "(0/(1|2|3))");
        assert_eq!(shape(Layout::Center, 2, WIDE), "(0|1)");
        assert_eq!(shape(Layout::Center, 6, WIDE), "((2/4)|0|(1/3/5))");
        assert_eq!(shape(Layout::Columns, 3, TALL), "(0|1|2)");
        assert_eq!(shape(Layout::Rows, 3, WIDE), "(0/1/2)");
        assert_eq!(shape(Layout::Grid, 5, WIDE), "((0|1|2)/(3|4))");
        assert_eq!(shape(Layout::Grid, 5, TALL), "((0|1)/(2|3)/4)");
        for layout in Layout::real() {
            assert_eq!(shape(*layout, 1, WIDE), "0");
        }
    }

    #[test]
    fn settings_change_the_shape() {
        let mut options = Tiling::default().options();
        options.split_by_ratio = false;
        let shape = |options: &Options, layout| drawn(&plan(layout, 4, options, TALL));
        assert_eq!(shape(&options, Layout::Dwindle), "(0/(1|(2/3)))");
        (options.count, options.side) = (2, MasterSide::Right);
        assert_eq!(shape(&options, Layout::Master), "((2/3)|(0/1))");
        options.size = 0.7;
        let Plan::Split(split) = plan(Layout::Master, 4, &options, TALL) else {
            panic!()
        };
        assert!((split.sizes[1] - 0.7).abs() < 1e-9);
        options.count = 5;
        assert_eq!(shape(&options, Layout::Master), "(0/1/2/3)");
    }

    #[test]
    fn areas_fill_everything_once() {
        let options = Tiling::default().options();
        for layout in Layout::real() {
            for area in [WIDE, TALL] {
                for count in 1..9 {
                    let plan = plan(*layout, count, &options, area);
                    let areas = plan.areas();
                    let mut windows: Vec<_> = areas.iter().map(|area| *area.window).collect();
                    windows.sort_unstable();
                    assert!(windows.into_iter().eq(0..count));
                    let all: f64 = areas.iter().map(|area| area.width * area.height).sum();
                    assert!((all - 1.0).abs() < 1e-9, "{layout:?} {count}");
                }
                let sample = sample(*layout, &options, area).unwrap();
                assert!((3..=5).contains(&sample.windows().len()));
            }
        }
        assert_eq!(sample(Layout::Off, &options, WIDE), None);
    }
}
