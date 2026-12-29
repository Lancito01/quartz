//! Works out the commands that turn a workspace into a layout, by trying steps on the model. The shortest way wins, since
//! every step shows on the screen. After neosoft's `arrange.ts` (MIT).

use super::{
    Axis,
    layouts::{Plan, PlanSplit},
    tree::{Id, Side, Tree},
};
use std::collections::BTreeMap;

/// Far more steps than any layout takes, in case a plan goes around in circles.
const MOST_STEPS: usize = 200;
/// How far a share can be off, as GlazeWM only takes whole percents.
pub const TOLERANCE: f64 = 0.011;

/// The shares in a tree that has a plan's shape, by the place and direction of each split.
pub type Shares = BTreeMap<String, Vec<f64>>;

enum Step {
    Move(Id, Axis, Side),
    Aim(Id, Axis),
}

/// A split with the one of the plan it matches, and where in the plan that is.
type Pair<'a, T> = (usize, &'a PlanSplit<T>, String);

/// Looks through the splits that only hold one thing.
fn unwrap(tree: &Tree, node: usize) -> usize {
    match *tree.children(node) {
        [only] => unwrap(tree, only),
        _ => node,
    }
}

/// What's in a split as it shows on the screen, where splits in splits of the same direction can't be told apart.
fn items(tree: &Tree, split: usize, axis: Axis) -> Vec<usize> {
    let children = tree.children(split).iter();
    let children = children.map(|child| unwrap(tree, *child));
    let inside = |child: usize| {
        if !tree.is_leaf(child) && tree.axis(child) == axis {
            items(tree, child, axis)
        } else {
            vec![child]
        }
    };
    children.flat_map(inside).collect()
}

/// The whole workspace, without splits around it that only hold one thing.
fn root(tree: &Tree) -> usize {
    let root = unwrap(tree, tree.root());
    if tree.is_leaf(root) {
        tree.root()
    } else {
        root
    }
}

/// The splits of a tree and a plan that match, or nothing if any don't.
fn pair_up<'a, T>(
    tree: &Tree,
    plan: &'a Plan<T>,
    same: &dyn Fn(&Id, &T) -> bool,
) -> Option<Vec<Pair<'a, T>>> {
    fn go<'a, T>(
        tree: &Tree,
        node: usize,
        plan: &'a Plan<T>,
        path: String,
        same: &dyn Fn(&Id, &T) -> bool,
        into: &mut Vec<Pair<'a, T>>,
    ) -> bool {
        match (tree.id(node), plan) {
            (Some(id), Plan::One(window)) => same(id, window),
            (None, Plan::Split(split)) => {
                let items = items(tree, node, tree.axis(node));
                if tree.axis(node) != split.axis || items.len() != split.children.len() {
                    return false;
                }
                let way = match split.axis {
                    Axis::Horizontal => "h",
                    Axis::Vertical => "v",
                };
                let path = path + way;
                into.push((node, split, path.clone()));
                let mut all = items.into_iter().zip(&split.children).enumerate();
                all.all(|(index, (item, child))| {
                    go(tree, item, child, format!("{path}{index}"), same, into)
                })
            }
            _ => false,
        }
    }
    let mut pairs = Vec::new();
    let start = unwrap(tree, tree.root());
    go(tree, start, plan, String::new(), same, &mut pairs).then_some(pairs)
}

fn is(id: &Id, window: &Id) -> bool {
    id == window
}

pub fn matches(tree: &Tree, plan: &Plan<Id>) -> bool {
    pair_up(tree, plan, &is).is_some()
}

/// The windows in the order of a plan made of their places in it, if the workspace has the plan's shape.
pub fn read_order(tree: &Tree, plan: &Plan<usize>) -> Option<Vec<Id>> {
    pair_up(tree, plan, &|_, _| true)?;
    let mut order: Vec<_> = plan.windows().into_iter().zip(tree.ids()).collect();
    order.sort_by_key(|(at, _)| **at);
    Some(order.into_iter().map(|(_, id)| id).collect())
}

fn is_alone(tree: &Tree, node: usize) -> bool {
    tree.parent(node)
        .is_some_and(|parent| tree.parent(parent).is_some() && tree.children(parent).len() == 1)
}

/// Takes a window that's alone in a split inside another one out of the inner one. GlazeWM would leave the outer one behind
/// empty once the window is gone.
fn loosen(tree: &mut Tree, id: &Id) {
    while let Some(leaf) = tree.find(id)
        && is_alone(tree, leaf)
        && let Some(parent) = tree.parent(leaf)
        && is_alone(tree, parent)
    {
        tree.aim(id, tree.axis(parent).other());
    }
}

/// Moves a window one step, without leaving an empty split behind or changing the focus.
fn shift(tree: &mut Tree, id: &Id, axis: Axis, side: Side) -> bool {
    let focused = tree.focused_id();
    loosen(tree, id);
    let moved = tree.step(id, axis, side);
    if let Some(focused) = focused.filter(|_| moved) {
        tree.refocus(&focused);
    }
    moved
}

fn take(tree: &mut Tree, step: &Step) -> bool {
    match step {
        Step::Move(id, axis, side) => shift(tree, id, *axis, *side),
        Step::Aim(id, axis) => {
            tree.aim(id, *axis);
            true
        }
    }
}

/// The first step that brings a split closer to its plan. Nothing if it's there.
fn next_step(tree: &Tree, split: usize, plan: &PlanSplit<Id>) -> Option<Step> {
    let axis = plan.axis;
    let items = items(tree, split, axis);
    let to = |node: usize, side| Some(Step::Move(tree.id(node)?.clone(), axis, side));

    for (index, child) in plan.children.iter().enumerate() {
        let item = *items.get(index)?;
        let members = match child {
            Plan::One(id) if tree.id(item) == Some(id) => continue,
            Plan::One(id) => return Some(Step::Move(id.clone(), axis, Side::Start)),
            Plan::Split(_) => child.windows(),
        };
        let is_member = |leaf: &usize| tree.id(*leaf).is_some_and(|id| members.contains(&id));
        let leaves = tree.leaves(item);
        if leaves.len() == members.len() && leaves.iter().all(is_member) {
            continue;
        }

        // The split that already holds most of them takes in the rest.
        let excess = |node: usize| {
            let leaves = tree.leaves(node);
            let there = leaves.iter().filter(|leaf| is_member(leaf)).count();
            leaves.len() as isize - 2 * there as isize
        };
        let hosts = items[index..].iter().copied().filter(|node| {
            let apart = tree.parent(*node).is_some_and(|p| tree.axis(p) != axis);
            excess(*node) < 0 && (!tree.is_leaf(*node) || apart)
        });
        let Some(host) = hosts.min_by_key(|node| excess(*node)) else {
            if tree.is_leaf(item) && is_member(&item) {
                return Some(Step::Aim(tree.id(item)?.clone(), axis.other()));
            }
            let mut rest = items[index..].iter().flat_map(|node| tree.leaves(*node));
            return match rest.find(is_member) {
                Some(nearest) => to(nearest, Side::Start),
                None => Some(Step::Move((*members.first()?).clone(), axis, Side::Start)),
            };
        };
        let stranger = tree.leaves(host).into_iter().rfind(|leaf| !is_member(leaf));
        if let Some(stranger) = stranger {
            return to(stranger, Side::End);
        }
        let position = items.iter().position(|node| *node == host)?;
        if position > index {
            return to(*tree.leaves(items[position - 1]).last()?, Side::End);
        }
        let mut rest = items[index + 1..]
            .iter()
            .flat_map(|node| tree.leaves(*node));
        return to(rest.find(is_member)?, Side::Start);
    }

    let nested = items.iter().zip(&plan.children);
    nested
        .filter(|(item, _)| !tree.is_leaf(**item))
        .find_map(|(item, child)| match child {
            Plan::Split(child) => next_step(tree, *item, child),
            Plan::One(_) => None,
        })
}

/// Moves the windows of a tree to where the plan has them, if there's a way. No longer than `most` commands.
fn follow(tree: &mut Tree, plan: &Plan<Id>, turn: Option<&Step>, most: usize) -> bool {
    let Plan::Split(split) = plan else {
        return matches(tree, plan);
    };
    if turn.is_some_and(|turn| !take(tree, turn)) {
        return false;
    }
    while tree.commands.len() <= most {
        if matches(tree, plan) {
            return true;
        }
        let root = root(tree);
        let step = if tree.axis(root) == split.axis {
            next_step(tree, root, split)
        } else {
            // One move across its direction turns a whole workspace around.
            let first = plan.windows().first().map(|id| (*id).clone());
            first.map(|id| Step::Move(id, split.axis, Side::Start))
        };
        if !step.is_some_and(|step| take(tree, &step)) {
            return false;
        }
    }
    false
}

/// How many splits in a node only hold another split.
fn nested(tree: &Tree, node: usize) -> usize {
    let children = tree.children(node);
    let own = matches!(children, [only] if !tree.is_leaf(*only));
    let inside = children.iter().map(|child| nested(tree, *child));
    inside.sum::<usize>() + usize::from(own)
}

/// What an arrangement takes, with what it leaves for later ones to deal with.
fn cost(tree: &Tree) -> usize {
    tree.commands.len() + nested(tree, tree.root())
}

/// The windows of a tree as planned, with the commands for it. Nothing if there's no way.
pub fn arrange(tree: &Tree, plan: &Plan<Id>) -> Option<Tree> {
    let mut starts = vec![None];
    if let Plan::Split(split) = plan
        && tree.axis(root(tree)) != split.axis
    {
        for id in plan.windows() {
            for side in [Side::Start, Side::End] {
                starts.push(Some(Step::Move(id.clone(), split.axis, side)));
            }
        }
    }
    let mut fresh = tree.clone();
    fresh.commands.clear();
    let mut best: Option<(usize, Tree)> = None;
    for start in starts {
        let mut tried = fresh.clone();
        let most = best.as_ref().map_or(MOST_STEPS, |(cost, _)| *cost);
        if !follow(&mut tried, plan, start.as_ref(), most) {
            continue;
        }
        let cost = cost(&tried);
        if best.as_ref().is_none_or(|(least, _)| cost < *least) {
            best = Some((cost, tried));
        }
    }
    best.map(|(_, tree)| tree)
}

/// The share of a split something in it has, where there may be more splits in between.
fn share(tree: &Tree, item: usize, split: usize) -> f64 {
    std::iter::successors(Some(item), |node| tree.parent(*node))
        .take_while(|node| *node != split)
        .map(|node| tree.size(node))
        .product()
}

pub fn read_shares(tree: &Tree, plan: &Plan<Id>) -> Shares {
    let pairs = pair_up(tree, plan, &is).unwrap_or_default();
    let shares = pairs.into_iter().map(|(split, _, path)| {
        let items = items(tree, split, tree.axis(split)).into_iter();
        (path, items.map(|item| share(tree, item, split)).collect())
    });
    shares.collect()
}

/// A split inside another one of the same direction, which looks like one but sizes its windows apart.
fn find_nested(tree: &Tree, split: usize, axis: Axis) -> Option<usize> {
    let mut children = tree.children(split).iter().map(|c| unwrap(tree, *c));
    children.find_map(|child| {
        if tree.is_leaf(child) {
            None
        } else if tree.axis(child) == axis {
            Some(child)
        } else {
            find_nested(tree, child, tree.axis(child))
        }
    })
}

/// Moves windows out of splits in splits that a plan has as one, in the order they're in.
fn straighten(tree: &mut Tree, plan: &Plan<Id>) {
    loop {
        let start = root(tree);
        let Some(inner) = find_nested(tree, start, tree.axis(start)) else {
            return;
        };
        let (Some(first), Some(last)) = (
            tree.children(inner).first().copied(),
            tree.children(inner).last().copied(),
        ) else {
            return;
        };
        let (node, side) = if tree.is_leaf(first) {
            (first, Side::Start)
        } else {
            (last, Side::End)
        };
        let Some(id) = tree.id(node).cloned() else {
            return;
        };
        let mut tried = tree.clone();
        if tree.commands.len() > MOST_STEPS
            || !shift(&mut tried, &id, tree.axis(inner), side)
            || !matches(&tried, plan)
        {
            return;
        }
        *tree = tried;
    }
}

/// Gives each window its share: the one in `kept` if there is one, and the plan's otherwise.
pub fn resize(tree: &mut Tree, plan: &Plan<Id>, kept: &Shares) {
    straighten(tree, plan);
    for (split, planned, path) in pair_up(tree, plan, &is).unwrap_or_default() {
        let saved = kept.get(&path);
        let wanted = saved
            .filter(|saved| saved.len() == planned.sizes.len())
            .unwrap_or(&planned.sizes);
        let children = tree.children(split).to_vec();
        let off = |tree: &Tree| {
            let mut all = children.iter().zip(wanted);
            all.any(|(child, share)| (tree.size(*child) - share).abs() >= TOLERANCE)
        };
        if !off(tree) {
            continue;
        }
        // Resizing one shrinks or grows the others by their size, so each is set against the first, and stays right while
        // the ones after it are. One that's in too many splits to be resized goes first.
        let mut parts: Vec<_> = children
            .iter()
            .copied()
            .zip(wanted.iter().copied())
            .collect();
        parts.sort_by_key(|(child, _)| tree.can_resize(*child));
        let Some(((first, whole), others)) = parts.split_first() else {
            continue;
        };
        for (child, share) in others {
            if !off(tree) {
                break;
            }
            let base = tree.size(*first) / (1.0 - tree.size(*child));
            let ratio = share / whole * base;
            tree.resize(*child, ratio / (1.0 + ratio));
        }
    }
}

/// Takes windows out of the splits they're alone in, as moving another one towards such a split puts it inside, when it should
/// have swapped places. The one with the focus stays in one, which is where the next window opens.
pub fn tidy(tree: &mut Tree) {
    let focused = tree.focused_id();
    for id in tree.ids() {
        loosen(tree, &id);
        if Some(&id) != focused.as_ref()
            && let Some(leaf) = tree.find(&id)
            && is_alone(tree, leaf)
            && let Some(parent) = tree.parent(leaf)
        {
            tree.aim(&id, tree.axis(parent).other());
        }
    }
}

/// Has the next window open this way beside this one. Alone in a split that makes no difference, the first command only takes
/// that away.
pub fn turn(tree: &mut Tree, id: &Id, axis: Axis) {
    for _ in 0..2 {
        tree.aim(id, axis);
    }
}

/// What the next window is called while it's only thought of.
pub const NEXT: &str = "next";

/// Sets where the next window opens, so that it takes the fewest moves to place. `plan` is the one with it.
pub fn aim_ahead(tree: &mut Tree, plan: &Plan<Id>) {
    let Some(focused) = tree.focused_id() else {
        return;
    };
    let cost = |axis: Option<Axis>| {
        let mut tried = tree.clone();
        tried.commands.clear();
        if let Some(axis) = axis {
            turn(&mut tried, &focused, axis);
        }
        // Turning it's half as bad as moving, which shows.
        let before = tried.commands.len();
        tried.open(NEXT.into());
        arrange(&tried, plan).map_or(usize::MAX, |there| 2 * there.commands.len() + before)
    };
    let now = cost(None);
    if now == 0 {
        return;
    }
    let ways = [Axis::Horizontal, Axis::Vertical].map(|axis| (cost(Some(axis)), axis));
    let best = if ways[1].0 < ways[0].0 {
        ways[1]
    } else {
        ways[0]
    };
    if best.0 < now {
        turn(tree, &focused, best.1);
    }
}
