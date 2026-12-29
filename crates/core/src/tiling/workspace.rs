//! Decides what to do with the windows of a workspace, from how they are now and what's remembered of them. After neosoft's
//! `workspace.ts` (MIT).

use super::{
    Key, Layout, NewWindows, Options,
    arrange::{
        NEXT, Shares, TOLERANCE, aim_ahead, arrange, matches, read_order, read_shares, resize,
        tidy, turn,
    },
    layouts::{Plan, Size, plan, split_axis},
    tree::{Command, Id, Tree},
};
use crate::glaze::{Kind, Node, Split, Tile, Workspace};

/// How many times in a row it tries to arrange the same windows.
const MOST_TRIES: u32 = 3;

#[derive(Clone, Debug, Default)]
pub struct Memory {
    /// The windows in the order of the layout. Those that float or are minimized keep their place for when they're back.
    order: Vec<Id>,
    /// Those that were tiled.
    pub tiled: Vec<Id>,
    /// None once the windows are to be put back, as if the layout had just been picked.
    pub key: Option<Key>,
    /// Where the layout had the windows. None if it wasn't followed.
    plan: Option<Plan<Id>>,
    /// Their sizes, which can differ from the layout's.
    shares: Shares,
    /// Someone moved the windows, which turns the layout off for them.
    pub by_hand: bool,
    /// How many times they were arranged since they were last in place.
    tries: u32,
    /// There's no way to have them in place.
    pub failed: bool,
    /// The sizes that were left after the last try, if they aren't as they should be: GlazeWM won't do better.
    best: Option<Shares>,
}

pub struct Outcome {
    pub memory: Memory,
    pub commands: Vec<Command>,
    /// Windows were moved or resized, so what became of it should be looked at.
    pub arranged: bool,
    /// It's because of windows that came or went, or another layout, and not to put something right.
    pub fresh: bool,
}

impl Memory {
    /// Puts back the windows that were moved or resized by hand, in the order they were in.
    pub fn forget_changes(&mut self) {
        self.key = None;
    }

    /// Doesn't count the last try, as being cut short says nothing about the layout. One is always left, since windows that
    /// are halfway would pass for moved by hand without it.
    pub fn forget_try(&mut self) {
        self.tries = self.tries.saturating_sub(1).max(1);
    }
}

pub fn tiles(split: &Split) -> Vec<&Tile> {
    fn inside(node: &Node) -> Vec<&Tile> {
        match node {
            Node::Window(tile) => vec![tile],
            Node::Split(split) => tiles(split),
        }
    }
    split.children.iter().flat_map(inside).collect()
}

/// The window that had the focus last.
fn focused(split: &Split) -> Option<&Tile> {
    let first = split.focus_order.first()?;
    split.children.iter().find_map(|node| match node {
        Node::Window(tile) if tile.id == *first => Some(tile),
        Node::Split(split) if split.id == *first => focused(split),
        _ => None,
    })
}

/// Whether a window is moved or resized with the mouse.
pub fn is_dragging(workspace: &Workspace) -> bool {
    tiles(&workspace.tree).iter().any(|tile| tile.dragged)
}

/// Puts the tiled windows in a new order, around the places of those that aren't.
fn reorder(order: &[Id], tiled: Vec<Id>) -> Vec<Id> {
    let all = tiled.clone();
    let mut next = tiled.into_iter();
    let mut reordered: Vec<Id> = order
        .iter()
        .filter_map(|id| {
            if all.contains(id) {
                next.next()
            } else {
                Some(id.clone())
            }
        })
        .collect();
    reordered.extend(next);
    reordered
}

fn insert(order: &[Id], added: &[Id], spot: NewWindows, focused: Option<&Id>) -> Vec<Id> {
    let beside = focused.and_then(|id| order.iter().position(|other| other == id));
    let at = match (spot, beside) {
        (NewWindows::First, _) => 0,
        (NewWindows::Focused, Some(at)) => at + 1,
        _ => order.len(),
    };
    [&order[..at], added, &order[at..]].concat()
}

/// The sizes to keep after windows opened or closed, as someone may have set them.
fn sizes_to_keep(tree: &Tree, plan: &Plan<Id>, added: &[Id], before: Option<&Memory>) -> Shares {
    let Some(before) = before else {
        return Shares::new();
    };
    // The sizes may not have been set yet.
    if before.tries > 0 {
        return before.shares.clone();
    }
    // Without the new windows, the others go back to the sizes they had.
    let mut without = tree.clone();
    for id in added {
        without.close(id);
    }
    if let Some(plan) = before.plan.as_ref().filter(|plan| matches(&without, plan)) {
        return read_shares(&without, plan);
    }
    let mut kept = before.shares.clone();
    for (path, sizes) in read_shares(tree, plan) {
        if let Some(there) = kept
            .get_mut(&path)
            .filter(|there| there.len() == sizes.len())
        {
            *there = sizes;
        }
    }
    kept
}

fn is_like(a: &Shares, b: &Shares) -> bool {
    let near = |a: &Vec<f64>, b: &Vec<f64>| {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < TOLERANCE)
    };
    a.len() == b.len()
        && a.iter()
            .all(|(path, a)| b.get(path).is_some_and(|b| near(a, b)))
}

/// What to do with the windows of a workspace now. None if they're to be left alone for the moment. `may_focus` is whether the
/// window that had the focus can be given it back.
pub fn tile(
    workspace: &Workspace,
    layout: Layout,
    options: &Options,
    before: Option<&Memory>,
    may_focus: bool,
) -> Option<Outcome> {
    // What's dragged or fullscreen goes back to its place by itself.
    let fullscreen = focused(&workspace.tree).is_some_and(|tile| tile.kind == Kind::Fullscreen);
    if fullscreen || is_dragging(workspace) {
        return None;
    }
    let mut tree = Tree::read(workspace, may_focus);
    let tiled = tree.ids();
    let is_tiled = |id: &Id| tiled.contains(id);
    let key = Key::of(layout, options);

    let there = tiles(&workspace.tree);
    let is_there = |id: &Id| there.iter().any(|tile| *tile.id == **id);
    let known: Vec<Id> = before.map_or(Vec::new(), |before| {
        before
            .order
            .iter()
            .filter(|id| is_there(id))
            .cloned()
            .collect()
    });
    let added: Vec<Id> = tiled
        .iter()
        .filter(|id| !known.contains(id))
        .cloned()
        .collect();
    let new_windows = before.is_none_or(|before| {
        before.tiled.len() != tiled.len() || !before.tiled.iter().all(is_tiled)
    });
    let mut memory = Memory {
        order: known.clone(),
        tiled: tiled.clone(),
        key: Some(key.clone()),
        ..Memory::default()
    };
    let same_key = before.is_some_and(|before| before.key.as_ref() == Some(&key));
    let done = |memory, commands, arranged, fresh| {
        Some(Outcome {
            memory,
            commands,
            arranged,
            fresh,
        })
    };
    if tiled.is_empty() {
        return done(memory, Vec::new(), false, true);
    }

    // Splits the window with the focus by its shape, and leaves the rest.
    let leave = |mut tree: Tree, mut memory: Memory, by_hand| {
        tidy(&mut tree);
        let id = tree.focused_id();
        let tile = id
            .as_ref()
            .and_then(|id| there.iter().find(|tile| *tile.id == **id));
        if let Some((id, tile)) = id.zip(tile).filter(|(_, tile)| tile.height > 0.0) {
            let size = Size {
                width: tile.width,
                height: tile.height,
            };
            turn(&mut tree, &id, split_axis(size, options.min_ratio));
        }
        memory.order = reorder(&known, tiled.clone());
        memory.by_hand = by_hand;
        done(memory, tree.commands, false, new_windows || !same_key)
    };
    if !layout.is_fixed() {
        return leave(tree, memory, false);
    }

    let area = Size {
        width: workspace.width,
        height: workspace.height,
    };
    let shape = plan(layout, tiled.len(), options, area);
    let plan_for = |order: &[Id]| {
        let order: Vec<&Id> = order.iter().filter(|id| is_tiled(id)).collect();
        plan(layout, order.len(), options, area).map(&|at| order[*at].clone())
    };
    // A monitor of another shape can change the layout too.
    let other_shape = |before: &Memory| {
        let there = before.plan.as_ref();
        !new_windows && there.is_some_and(|there| *there != plan_for(&before.order))
    };
    let new_layout = !same_key || before.is_some_and(other_shape);
    let was_by_hand = before.is_some_and(|before| before.by_hand) && !options.force;
    if was_by_hand && !new_layout && tiled.len() > 1 {
        return leave(tree, memory, true);
    }

    // The order on the screen counts where the layout wasn't followed before.
    memory.order = if before.is_some_and(|before| before.plan.is_some()) {
        let by_focus = tree.by_focus(tree.root()).into_iter();
        let opened = by_focus
            .filter_map(|leaf| tree.id(leaf))
            .find(|id| known.contains(id));
        insert(&known, &added, options.new_windows, opened)
    } else {
        let order = read_order(&tree, &shape).unwrap_or_else(|| tiled.clone());
        reorder(&known, order)
    };
    let mut plan = plan_for(&memory.order);
    let mut placed = matches(&tree, &plan);
    let fresh = new_windows || new_layout;
    let tries = before.map_or(0, |before| if fresh { 0 } else { before.tries });
    let failed = !fresh && before.is_some_and(|before| before.failed);

    if !placed && !fresh && tries == 0 && !failed && !options.force {
        let Some(moved) = read_order(&tree, &shape) else {
            return leave(tree, memory, true);
        };
        memory.order = reorder(&memory.order, moved);
        plan = plan_for(&memory.order);
        placed = matches(&tree, &plan);
    }

    let given = before
        .filter(|_| !fresh)
        .and_then(|before| before.best.as_ref());
    memory.best = given.cloned();
    let good_enough =
        |tree: &Tree| given.is_some_and(|best| is_like(best, &read_shares(tree, &plan)));
    // Windows that were in place already when they were first seen keep their sizes.
    let settled = placed
        && (before.is_none() || !(fresh || tries > 0 || options.force) || good_enough(&tree));
    if !settled && !failed && tries < MOST_TRIES {
        if let Some(mut arranged) = arrange(&tree, &plan) {
            placed = true;
            let kept = if new_layout || options.force {
                Shares::new()
            } else {
                sizes_to_keep(&tree, &plan, &added, before)
            };
            resize(&mut arranged, &plan, &kept);
            tree = arranged;
        }
    } else if !settled && placed {
        memory.best = Some(read_shares(&tree, &plan));
    }
    if !placed {
        memory.failed = true;
        return done(memory, Vec::new(), false, fresh);
    }

    let arranged = !tree.commands.is_empty();
    if arranged {
        memory.tries = tries + 1;
    }
    memory.shares = read_shares(&tree, &plan);
    memory.plan = Some(plan);

    tidy(&mut tree);
    let order: Vec<Id> = memory
        .order
        .iter()
        .filter(|id| is_tiled(id))
        .cloned()
        .collect();
    let next: Id = NEXT.into();
    let then = insert(
        &order,
        &[next],
        options.new_windows,
        tree.focused_id().as_ref(),
    );
    let with_next = super::layouts::plan(layout, then.len(), options, area);
    aim_ahead(&mut tree, &with_next.map(&|at| then[*at].clone()));
    done(memory, tree.commands, arranged, fresh)
}
