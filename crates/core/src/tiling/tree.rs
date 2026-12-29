//! A model of how GlazeWM keeps the tiling windows of a workspace, to know what its commands will do. After neosoft's
//! `tree.ts` (MIT). Where it's wrong nothing breaks, as what became of the commands is looked at.

use super::Axis;
use crate::glaze::{self, Kind, Workspace};
use std::sync::Arc;

pub type Id = Arc<str>;

/// Towards the start or the end of an axis: left or right, up or down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Start,
    End,
}

/// What GlazeWM is told, and the window it's about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub id: Id,
    pub text: String,
    /// It gives the focus back.
    pub focus: bool,
}

/// GlazeWM never makes a window smaller than this share of what it's in.
const LEAST: f64 = 0.01;

#[derive(Clone, Debug)]
struct Node {
    parent: Option<usize>,
    /// Its share of its parent, from 0 to 1.
    size: f64,
    kind: Inside,
}

#[derive(Clone, Debug)]
enum Inside {
    Leaf(Id),
    Split {
        axis: Axis,
        children: Vec<usize>,
        /// The children, starting with the one that had the focus last.
        order: Vec<usize>,
    },
}

const ROOT: usize = 0;

/// Nodes are called by their number, which stays the same. Those that are gone keep theirs, without a parent.
#[derive(Clone, Debug)]
pub struct Tree {
    nodes: Vec<Node>,
    /// Whether its window with the focus is the one that has it out of all, and should keep it.
    pub has_focus: bool,
    /// What was done to it, in order.
    pub commands: Vec<Command>,
}

fn remove(list: &mut Vec<usize>, item: usize) {
    list.retain(|other| *other != item);
}

fn shift_to(list: &mut Vec<usize>, item: usize, index: usize) {
    remove(list, item);
    list.insert(index.min(list.len()), item);
}

fn index_of(list: &[usize], item: usize) -> usize {
    list.iter().position(|other| *other == item).unwrap_or(0)
}

impl Tree {
    /// The tiling windows of a workspace. The others have no part in its layout. Without `may_focus` it leaves the focus
    /// wherever it goes.
    pub fn read(workspace: &Workspace, may_focus: bool) -> Self {
        let mut tree = Self {
            nodes: Vec::new(),
            has_focus: false,
            commands: Vec::new(),
        };
        tree.read_split(&workspace.tree, None);
        tree.has_focus &= may_focus;
        tree
    }

    fn read_split(&mut self, given: &glaze::Split, parent: Option<usize>) -> Option<usize> {
        let at = self.nodes.len();
        self.nodes.push(Node {
            parent,
            size: if parent.is_some() { given.share } else { 1.0 },
            kind: Inside::Split {
                axis: given.direction.unwrap_or(Axis::Horizontal),
                children: Vec::new(),
                order: Vec::new(),
            },
        });
        let mut there = Vec::new();
        for child in &given.children {
            let (id, node) = match child {
                glaze::Node::Window(tile) if tile.kind == Kind::Tiling => {
                    self.has_focus |= tile.has_focus;
                    self.nodes.push(Node {
                        parent: Some(at),
                        size: tile.share,
                        kind: Inside::Leaf(tile.id.as_str().into()),
                    });
                    (&tile.id, Some(self.nodes.len() - 1))
                }
                glaze::Node::Window(tile) => (&tile.id, None),
                glaze::Node::Split(split) => (&split.id, self.read_split(split, Some(at))),
            };
            there.extend(node.map(|node| (id, node)));
        }
        // A closed window can leave an empty split behind.
        if there.is_empty() && parent.is_some() {
            self.nodes.truncate(at);
            return None;
        }
        let known = given.focus_order.iter();
        let mut focused: Vec<usize> = known
            .filter_map(|id| there.iter().find(|(other, _)| *other == id))
            .map(|(_, node)| *node)
            .collect();
        for (_, node) in &there {
            if !focused.contains(node) {
                focused.push(*node);
            }
        }
        if let Inside::Split {
            children, order, ..
        } = &mut self.nodes[at].kind
        {
            (*children, *order) = (there.into_iter().map(|(_, node)| node).collect(), focused);
        }
        Some(at)
    }

    pub fn root(&self) -> usize {
        ROOT
    }

    pub fn id(&self, node: usize) -> Option<&Id> {
        match &self.nodes[node].kind {
            Inside::Leaf(id) => Some(id),
            Inside::Split { .. } => None,
        }
    }

    pub fn is_leaf(&self, node: usize) -> bool {
        self.id(node).is_some()
    }

    pub fn size(&self, node: usize) -> f64 {
        self.nodes[node].size
    }

    pub fn parent(&self, node: usize) -> Option<usize> {
        self.nodes[node].parent
    }

    pub fn children(&self, node: usize) -> &[usize] {
        match &self.nodes[node].kind {
            Inside::Split { children, .. } => children,
            Inside::Leaf(_) => &[],
        }
    }

    /// Horizontal for a window, which nothing asks for.
    pub fn axis(&self, node: usize) -> Axis {
        match self.nodes[node].kind {
            Inside::Split { axis, .. } => axis,
            Inside::Leaf(_) => Axis::Horizontal,
        }
    }

    fn order(&self, node: usize) -> &[usize] {
        match &self.nodes[node].kind {
            Inside::Split { order, .. } => order,
            Inside::Leaf(_) => &[],
        }
    }

    fn set_axis(&mut self, node: usize, to: Axis) {
        if let Inside::Split { axis, .. } = &mut self.nodes[node].kind {
            *axis = to;
        }
    }

    /// Changes both lists of a split.
    fn lists(&mut self, node: usize, change: impl FnOnce(&mut Vec<usize>, &mut Vec<usize>)) {
        if let Inside::Split {
            children, order, ..
        } = &mut self.nodes[node].kind
        {
            change(children, order);
        }
    }

    /// The windows under a node, from left to right and top to bottom.
    pub fn leaves(&self, node: usize) -> Vec<usize> {
        self.under(node, &|node| self.children(node))
    }

    /// The same, starting with the one that had the focus last.
    pub fn by_focus(&self, node: usize) -> Vec<usize> {
        self.under(node, &|node| self.order(node))
    }

    fn under<'a>(&'a self, node: usize, list: &dyn Fn(usize) -> &'a [usize]) -> Vec<usize> {
        if self.is_leaf(node) {
            return vec![node];
        }
        list(node)
            .iter()
            .flat_map(|child| self.under(*child, list))
            .collect()
    }

    pub fn ids(&self) -> Vec<Id> {
        let leaves = self.leaves(ROOT).into_iter();
        leaves.filter_map(|leaf| self.id(leaf).cloned()).collect()
    }

    pub fn find(&self, id: &str) -> Option<usize> {
        let mut leaves = self.leaves(ROOT).into_iter();
        leaves.find(|leaf| self.id(*leaf).is_some_and(|other| **other == *id))
    }

    /// The window the next one opens beside.
    pub fn focused(&self) -> Option<usize> {
        self.by_focus(ROOT).first().copied()
    }

    pub fn focused_id(&self) -> Option<Id> {
        self.id(self.focused()?).cloned()
    }

    fn ancestors(&self, node: usize) -> Vec<usize> {
        std::iter::successors(self.parent(node), |node| self.parent(*node)).collect()
    }

    fn siblings(&self, node: usize) -> Vec<usize> {
        let all = self.parent(node).map_or(&[][..], |at| self.children(at));
        all.iter().copied().filter(|other| *other != node).collect()
    }

    /// The node itself, or what it's in, that's right in `split`.
    fn towards(&self, split: usize, node: usize) -> Option<usize> {
        let mut up = std::iter::once(node).chain(self.ancestors(node));
        up.find(|one| self.parent(*one) == Some(split))
    }

    /// Resizes a node, and those beside it make up for that by their size.
    fn resize_node(&mut self, node: usize, target: f64) {
        let siblings = self.siblings(node);
        if siblings.is_empty() {
            self.nodes[node].size = 1.0;
            return;
        }
        let most = 1.0 - siblings.len() as f64 * LEAST;
        let size = target.max(LEAST).min(most);
        let delta = size - self.nodes[node].size;
        self.nodes[node].size = size;
        self.spread(&siblings, -delta);
    }

    fn spread(&mut self, nodes: &[usize], delta: f64) {
        let available: f64 = nodes.iter().map(|node| self.size(*node) - LEAST).sum();
        if available > 0.0 {
            for node in nodes {
                let size = &mut self.nodes[*node].size;
                *size += (*size - LEAST) / available * delta;
            }
        }
    }

    /// Puts what's in a split in its place.
    fn flatten(&mut self, split: usize) {
        let Some(parent) = self.parent(split) else {
            return;
        };
        let (mut children, mut order) = (Vec::new(), Vec::new());
        self.lists(split, |all, focused| {
            (children, order) = (std::mem::take(all), std::mem::take(focused));
        });
        let size = self.size(split);
        for child in &children {
            self.nodes[*child].parent = Some(parent);
            self.nodes[*child].size *= size;
        }
        self.nodes[split].parent = None;
        self.lists(parent, |all, focused| {
            for (list, inner) in [(all, children), (focused, order)] {
                let at = index_of(list, split);
                list.splice(at..=at, inner);
            }
        });
    }

    /// Takes out the splits in `parent` that make no difference.
    fn flatten_redundant(&mut self, parent: usize) {
        let children = self.children(parent).to_vec();
        if let [only] = children[..] {
            if !self.is_leaf(only) {
                self.flatten(only);
                self.set_axis(parent, self.axis(parent).other());
            }
            return;
        }
        for child in children {
            if self.is_leaf(child) || self.axis(child) != self.axis(parent) {
                continue;
            }
            if let [only] = *self.children(child)
                && !self.is_leaf(only)
            {
                self.flatten(only);
            }
            self.flatten(child);
        }
    }

    fn detach(&mut self, node: usize) {
        if let Some(parent) = self.parent(node)
            && self.parent(parent).is_some()
            && self.children(parent).len() == 1
        {
            self.flatten(parent);
        }
        let Some(parent) = self.parent(node) else {
            return;
        };
        self.lists(parent, |children, order| {
            remove(children, node);
            remove(order, node);
        });
        self.nodes[node].parent = None;
        self.spread(&self.children(parent).to_vec(), self.size(node));
    }

    fn attach(&mut self, node: usize, parent: usize, index: usize) {
        self.lists(parent, |children, order| {
            children.insert(index.min(children.len()), node);
            order.push(node);
        });
        self.nodes[node].parent = Some(parent);
        self.nodes[node].size = 0.0;
        self.resize_node(node, 1.0 / self.children(parent).len() as f64);
    }

    /// Makes a node the last to have had the focus, up to and with what it's in at `end`.
    fn focus_node(&mut self, node: usize, end: Option<usize>) {
        for child in [vec![node], self.ancestors(node)].concat() {
            if let Some(parent) = self.parent(child) {
                self.lists(parent, |_, order| shift_to(order, child, 0));
            }
            if Some(child) == end {
                return;
            }
        }
    }

    /// Moves a node to another split, or within its own.
    fn relocate(&mut self, node: usize, target: usize, index: usize) {
        if self.parent(node) == Some(target) {
            self.lists(target, |children, _| shift_to(children, node, index));
            return;
        }
        let ancestors = self.ancestors(node);
        let targets = [vec![target], self.ancestors(target)].concat();
        let Some(common) = ancestors.iter().copied().find(|one| targets.contains(one)) else {
            return;
        };
        let Some(from) = self.towards(common, node) else {
            return;
        };
        let focus_index = index_of(self.order(common), from);

        if common == target {
            self.detach(node);
            self.attach(node, target, index);
            self.lists(target, |_, order| shift_to(order, node, focus_index));
            return;
        }
        let Some(to) = self.towards(common, target) else {
            return;
        };
        let had_focus = self.by_focus(from).first() == Some(&node);
        let is_first = focus_index < index_of(self.order(common), to);
        self.detach(node);
        self.attach(node, target, index);
        if is_first {
            self.focus_node(node, Some(to));
            if had_focus {
                self.lists(common, |_, order| shift_to(order, to, focus_index));
            }
        }
        for ancestor in ancestors.into_iter().take(3).rev() {
            self.flatten_redundant(ancestor);
        }
    }

    /// The window of a split that one coming in from `side` ends up beside.
    fn window_at(&self, split: usize, axis: Axis, side: Side) -> Option<usize> {
        let child = if self.axis(split) != axis {
            self.order(split).first()
        } else if side == Side::Start {
            self.children(split).first()
        } else {
            self.children(split).last()
        };
        let child = *child?;
        if self.is_leaf(child) {
            Some(child)
        } else {
            self.window_at(child, axis, side)
        }
    }

    fn told(&mut self, id: Id, text: String) {
        self.commands.push(Command {
            id,
            text,
            focus: false,
        });
    }

    /// Moves a window one step. At the edge of the workspace it does nothing and gives `false`, as GlazeWM would send the
    /// window to another monitor.
    pub fn step(&mut self, id: &Id, axis: Axis, side: Side) -> bool {
        let Some(node) = self.find(id) else {
            return false;
        };
        let Some(inside) = self.parent(node) else {
            return false;
        };
        // Alone in a split, it moves as if that weren't there.
        let alone = self.parent(inside).is_some() && self.siblings(node).is_empty();
        let holder = if alone { inside } else { node };
        let Some(parent) = self.parent(holder) else {
            return false;
        };
        let along = self.axis(parent) == axis;
        let children = self.children(parent);
        let at = index_of(children, holder);
        let sibling = match side {
            _ if !along => None,
            Side::Start => at.checked_sub(1),
            Side::End => Some(at + 1),
        };
        let sibling = sibling.and_then(|at| children.get(at)).copied();
        let edge = sibling.is_none() && (along || children.len() == 1);
        if edge && self.parent(parent).is_none() {
            return false;
        }
        if alone {
            self.flatten(inside);
        }

        match sibling {
            Some(sibling) if self.is_leaf(sibling) => {
                let index = index_of(self.children(parent), sibling);
                self.relocate(node, parent, index);
            }
            Some(sibling) => {
                let from = match side {
                    Side::Start => Side::End,
                    Side::End => Side::Start,
                };
                let beside = self.window_at(sibling, axis, from);
                let Some((beside, target)) = beside.and_then(|one| Some((one, self.parent(one)?)))
                else {
                    return false;
                };
                let before = side == Side::End && self.axis(target) == axis;
                let index = index_of(self.children(target), beside) + usize::from(!before);
                self.relocate(node, target, index);
            }
            None => {
                let mut up = self.ancestors(parent).into_iter();
                let ancestor = up.find(|split| self.axis(*split) == axis);
                let there = ancestor.and_then(|split| Some((split, self.towards(split, node)?)));
                if let Some((ancestor, child)) = there {
                    let index = index_of(self.children(ancestor), child);
                    self.relocate(node, ancestor, index + usize::from(side == Side::End));
                } else {
                    self.turn_around(node, side);
                }
            }
        }
        let direction = match (axis, side) {
            (Axis::Horizontal, Side::Start) => "left",
            (Axis::Horizontal, Side::End) => "right",
            (Axis::Vertical, Side::Start) => "up",
            (Axis::Vertical, Side::End) => "down",
        };
        self.told(id.clone(), format!("move --direction {direction}"));
        true
    }

    fn split(&mut self, axis: Axis, size: f64, parent: usize, order: Vec<usize>) -> usize {
        self.nodes.push(Node {
            parent: Some(parent),
            size,
            kind: Inside::Split {
                axis,
                children: order.clone(),
                order,
            },
        });
        self.nodes.len() - 1
    }

    /// Puts a window on one side of the workspace, and everything else on the other.
    fn turn_around(&mut self, node: usize, side: Side) {
        let axis = self.axis(ROOT);
        let others: Vec<_> = self.children(ROOT).to_vec();
        let others: Vec<_> = others.into_iter().filter(|one| *one != node).collect();
        if others.len() > 1 {
            let size = others.iter().map(|one| self.size(*one)).sum();
            let split = self.split(axis, size, ROOT, others.clone());
            for child in &others {
                self.nodes[*child].parent = Some(split);
                self.nodes[*child].size /= size;
            }
            let mut focused = Vec::new();
            self.lists(ROOT, |children, order| {
                focused = order.iter().copied().filter(|one| *one != node).collect();
                for list in [children, order] {
                    let first = list.iter().position(|one| *one != node).unwrap_or(0);
                    list.insert(first, split);
                    list.retain(|one| !others.contains(one));
                }
            });
            self.lists(split, |_, order| *order = focused);
        }
        self.set_axis(ROOT, axis.other());
        let end = self.children(ROOT).len();
        self.relocate(node, ROOT, if side == Side::Start { 0 } else { end });
        self.flatten_redundant(ROOT);
        self.resize_node(node, 0.5);
    }

    /// Sets the way the next window opens beside this one.
    pub fn aim(&mut self, id: &Id, axis: Axis) {
        let Some((node, parent)) = self
            .find(id)
            .and_then(|node| Some((node, self.parent(node)?)))
        else {
            return;
        };
        if self.axis(parent) == axis {
            return;
        }
        if self.children(parent).len() > 1 {
            let split = self.split(axis, self.size(node), parent, vec![node]);
            self.lists(parent, |children, order| {
                for list in [children, order] {
                    let at = index_of(list, node);
                    list[at] = split;
                }
            });
            self.nodes[node].parent = Some(split);
            self.nodes[node].size = 1.0;
        } else if self.parent(parent).is_some() {
            self.flatten(parent);
        } else {
            self.set_axis(parent, axis);
        }
        let way = match axis {
            Axis::Horizontal => "horizontal",
            Axis::Vertical => "vertical",
        };
        self.told(id.clone(), format!("set-tiling-direction {way}"));
    }

    /// Gives the focus back to a window. Moving another one can take it, as one that's moved out of a split counts as having
    /// the focus if the split had it.
    pub fn refocus(&mut self, id: &Id) {
        let Some(node) = self.find(id) else { return };
        // In a workspace without the focus, this would take it from the one that has it.
        if !self.has_focus || self.focused() == Some(node) {
            return;
        }
        self.focus_node(node, None);
        self.commands.push(Command {
            id: id.clone(),
            text: format!("focus --container-id {id}"),
            focus: true,
        });
    }

    /// What changes its size when a window is resized along an axis.
    fn resized_with(&self, leaf: usize, axis: Axis) -> Option<usize> {
        let parent = self.parent(leaf)?;
        if self.axis(parent) != axis {
            return self.parent(parent).map(|_| parent);
        }
        if self.children(parent).len() > 1 {
            return Some(leaf);
        }
        let above = self.parent(parent)?;
        self.parent(above).map(|_| above)
    }

    /// The window in a node that a command can resize the node through.
    fn handle(&self, node: usize) -> Option<usize> {
        let axis = self.axis(self.parent(node)?);
        let mut leaves = self.leaves(node).into_iter();
        leaves.find(|leaf| self.resized_with(*leaf, axis) == Some(node))
    }

    pub fn can_resize(&self, node: usize) -> bool {
        self.handle(node).is_some()
    }

    /// Resizes a node to a share of its parent, through one of the windows in it.
    pub fn resize(&mut self, node: usize, share: f64) {
        let Some((leaf, parent)) = self.handle(node).zip(self.parent(node)) else {
            return;
        };
        // GlazeWM reads whole percents only.
        let percent = (share * 100.0).round();
        // It's there already, as near as it can be told.
        if (percent / 100.0 - self.size(node)).abs() < 1e-4 {
            return;
        }
        self.resize_node(node, percent / 100.0);
        let side = match self.axis(parent) {
            Axis::Horizontal => "width",
            Axis::Vertical => "height",
        };
        if let Some(id) = self.id(leaf).cloned() {
            self.told(id, format!("size --{side} {percent}%"));
        }
    }

    /// Adds a window where GlazeWM opens the next one.
    pub fn open(&mut self, id: Id) {
        let focused = self.focused();
        self.nodes.push(Node {
            parent: None,
            size: 0.0,
            kind: Inside::Leaf(id),
        });
        let node = self.nodes.len() - 1;
        let beside = focused.and_then(|one| Some((one, self.parent(one)?)));
        let (parent, index) = beside.map_or((ROOT, 0), |(one, parent)| {
            (parent, index_of(self.children(parent), one) + 1)
        });
        self.attach(node, parent, index);
        self.focus_node(node, None);
    }

    pub fn close(&mut self, id: &str) {
        let Some(node) = self.find(id) else { return };
        let ancestors = self.ancestors(node);
        self.detach(node);
        for ancestor in ancestors.into_iter().take(3).rev() {
            self.flatten_redundant(ancestor);
        }
    }

    /// Someone clicks a window.
    /// The rest is only for what stands in for GlazeWM in tests, here and on the screen.
    pub fn click(&mut self, id: &str) {
        if let Some(node) = self.find(id) {
            self.focus_node(node, None);
        }
    }

    /// What GlazeWM does with a `size` for a window.
    pub fn size_to(&mut self, id: &str, axis: Axis, share: f64) {
        let leaf = self.find(id);
        if let Some(node) = leaf.and_then(|leaf| self.resized_with(leaf, axis)) {
            self.resize_node(node, share);
        }
    }

    /// Nothing in it, for a workspace that's only a model.
    pub fn empty() -> Self {
        Self::read(&Workspace::default(), true)
    }

    /// As GlazeWM would say it.
    pub fn told_as(&self, node: usize, area: (f64, f64), focused: Option<&str>) -> glaze::Split {
        let name = |node: usize| match self.id(node) {
            Some(id) => id.to_string(),
            None => format!("split{node}"),
        };
        let axis = self.axis(node);
        let child = |child: &usize| {
            let share = self.size(*child);
            let area = match axis {
                Axis::Horizontal => (area.0 * share, area.1),
                Axis::Vertical => (area.0, area.1 * share),
            };
            match self.id(*child) {
                Some(id) => glaze::Node::Window(glaze::Tile {
                    id: id.to_string(),
                    share,
                    width: area.0,
                    height: area.1,
                    has_focus: focused == Some(id),
                    ..Default::default()
                }),
                None => glaze::Node::Split(self.told_as(*child, area, focused)),
            }
        };
        glaze::Split {
            id: name(node),
            share: self.size(node),
            direction: Some(axis),
            focus_order: self.order(node).iter().map(|one| name(*one)).collect(),
            children: self.children(node).iter().map(child).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(name: &str) -> Id {
        name.into()
    }

    /// As text: `|` between things side by side, `/` between those on top of each other.
    fn drawn(tree: &Tree, node: usize) -> String {
        if let Some(id) = tree.id(node) {
            return id.to_string();
        }
        let sign = match tree.axis(node) {
            Axis::Horizontal => "|",
            Axis::Vertical => "/",
        };
        let children: Vec<_> = tree
            .children(node)
            .iter()
            .map(|c| drawn(tree, *c))
            .collect();
        match &children[..] {
            [only] => format!("({only}{sign})"),
            all => format!("({})", all.join(sign)),
        }
    }

    fn with(names: &str) -> Tree {
        let mut tree = Tree::empty();
        for name in names.chars() {
            tree.open(name.to_string().into());
        }
        tree
    }

    #[test]
    fn windows_open_beside_the_one_with_the_focus() {
        let mut tree = with("ab");
        tree.aim(&id("b"), Axis::Vertical);
        assert_eq!(drawn(&tree, ROOT), "(a|(b/))");
        tree.open(id("c"));
        assert_eq!(drawn(&tree, ROOT), "(a|(b/c))");
        tree.click("a");
        tree.open(id("d"));
        assert_eq!(drawn(&tree, ROOT), "(a|d|(b/c))");
        let sizes: f64 = tree.children(ROOT).iter().map(|c| tree.size(*c)).sum();
        assert!((sizes - 1.0).abs() < 1e-9);
        for name in ["c", "d", "a"] {
            tree.close(name);
        }
        assert_eq!(drawn(&tree, ROOT), "(b/)");
    }

    #[test]
    fn windows_move_one_step_and_never_off_the_workspace() {
        let mut tree = with("abc");
        assert!(tree.step(&id("c"), Axis::Horizontal, Side::Start));
        assert_eq!(drawn(&tree, ROOT), "(a|c|b)");
        assert!(!tree.step(&id("a"), Axis::Horizontal, Side::Start));
        // Across, it takes one side of the workspace.
        assert!(tree.step(&id("b"), Axis::Vertical, Side::End));
        assert_eq!(drawn(&tree, ROOT), "((a|c)/b)");
        // And back into the split, beside the one that had the focus last.
        assert!(tree.step(&id("b"), Axis::Vertical, Side::Start));
        assert_eq!(drawn(&tree, ROOT), "(a|c|b)");
        let told: Vec<_> = tree.commands.iter().map(|one| one.text.as_str()).collect();
        assert_eq!(
            told,
            [
                "move --direction left",
                "move --direction down",
                "move --direction up"
            ]
        );
        let mut one = with("a");
        assert!(!one.step(&id("a"), Axis::Vertical, Side::Start));
    }

    #[test]
    fn sizes_are_whole_percents_and_make_one() {
        let mut tree = with("abc");
        let first = tree.children(ROOT)[0];
        tree.resize(first, 0.556);
        assert_eq!(tree.commands[0].text, "size --width 56%");
        tree.resize(first, 0.56);
        assert_eq!(tree.commands.len(), 1);
        let sizes: Vec<_> = tree.children(ROOT).iter().map(|c| tree.size(*c)).collect();
        assert!((sizes[1] - 0.22).abs() < 1e-9 && (sizes.iter().sum::<f64>() - 1.0).abs() < 1e-9);
    }
}
