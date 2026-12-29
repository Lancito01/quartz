//! Decides when to look at the windows and what to send, whatever happens in between. It hears of events and of what became
//! of each command, and never sends the next one before that. Who has the connection asks for the windows once for each time
//! `wants` says so, and sends what `next` gives.
//!
//! It can't go around in circles: after its own commands it looks once more, an arrangement is tried three times at most, and
//! who keeps moving things back (another tiler) is left alone after `MOST_PASSES`.

use super::{
    Key, Layout, Place, Tiling, each,
    tree::{Command, Id},
    workspace::{Memory, is_dragging, tile},
};
use crate::glaze::{Event, Monitor, Workspace, is_plain};
use std::{
    collections::{HashMap, VecDeque},
    time::Duration,
};

/// How often the same windows may be put right within `SPAN`.
const MOST_PASSES: usize = 6;
const SPAN: Duration = Duration::from_secs(10);

/// What it goes by, which only exists while tiling is on.
#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    pub tiling: Tiling,
    /// Looks again when a window was resized, where GlazeWM says so.
    pub live: bool,
}

#[derive(Default)]
struct Entry {
    memory: Option<Memory>,
    /// When it was put right lately, although nothing new had happened.
    passes: VecDeque<Duration>,
    /// Someone else keeps changing it. The windows and the layout it was then: other ones are a new start.
    left_alone: Option<(Vec<Id>, Option<Key>)>,
    /// As it was when there was nothing to do.
    seen: Option<Workspace>,
}

#[derive(Default)]
pub struct Engine {
    setup: Option<Setup>,
    paused: bool,
    entries: HashMap<String, Entry>,
    queue: VecDeque<Command>,
    /// What waits for its answer.
    sent: Option<String>,
    /// The workspaces whose windows are being moved.
    arranging: Vec<String>,
    /// The window that had the focus when the commands were made, until the focus moves on.
    focused: Option<String>,
    interrupted: bool,
    /// Something happened since the windows were last asked for, and since those that come next were.
    wants: bool,
    expects: bool,
    /// A window is being dragged, whose end nobody says.
    held: bool,
    notes: Vec<String>,
}

impl Engine {
    /// Other settings, or none to stop.
    pub fn set(&mut self, setup: Option<Setup>) {
        if setup == self.setup {
            return;
        }
        if setup.is_none() {
            *self = Self {
                paused: self.paused,
                sent: self.sent.take(),
                ..Self::default()
            };
            return;
        }
        self.setup = setup;
        self.look_again();
        // What's under way may be for a layout that's gone.
        self.interrupted |= self.is_busy();
    }

    pub fn is_on(&self) -> bool {
        self.setup.is_some()
    }

    /// Another connection: GlazeWM may be a new one, whose windows have other ids.
    pub fn restart(&mut self) {
        *self = Self {
            setup: self.setup.take(),
            wants: true,
            ..Self::default()
        };
    }

    pub fn pause(&mut self, paused: bool) {
        if paused == self.paused {
            return;
        }
        self.paused = paused;
        self.wants = true;
        if paused {
            self.stop();
        }
    }

    /// Whether it wants to hear of windows that are resized.
    pub fn is_live(&self) -> bool {
        self.setup.as_ref().is_some_and(|setup| setup.live)
    }

    /// Puts the windows of a workspace back in their layout.
    pub fn reset(&mut self, workspace: &str) {
        if let Some(entry) = self.entries.get_mut(workspace) {
            if let Some(memory) = &mut entry.memory {
                memory.forget_changes();
            }
            (entry.left_alone, entry.seen) = (None, None);
            entry.passes.clear();
            self.wants = true;
        }
    }

    fn look_again(&mut self) {
        self.wants = true;
        for entry in self.entries.values_mut() {
            entry.seen = None;
        }
    }

    /// Something happened. Gives whether it's news to anybody.
    pub fn hear(&mut self, event: &Event) -> bool {
        match event {
            Event::Resized if !self.is_live() => return false,
            // One made by hand lasts until the next window has the focus. It's how another tiler would be answered, too.
            Event::Direction => return true,
            Event::Focus(id) if id.is_some() && *id == self.focused => {}
            Event::Focus(_) => (self.interrupted, self.focused) = (true, None),
            Event::Windows => self.interrupted = true,
            Event::Resized | Event::Other => {}
        }
        self.wants = true;
        true
    }

    /// Whether the windows are to be asked for. Not while they're being moved.
    pub fn wants(&self) -> bool {
        self.is_on() && !self.paused && self.wants && !self.is_busy()
    }

    /// Whether the end of a drag has to be waited for.
    pub fn is_held(&self) -> bool {
        self.held && self.is_on() && !self.paused
    }

    /// It was waited for.
    pub fn stir(&mut self) {
        self.wants = true;
    }

    pub fn is_busy(&self) -> bool {
        self.sent.is_some() || !self.queue.is_empty()
    }

    /// The windows were asked for: the answer has all that happened until now.
    pub fn asked(&mut self) {
        self.expects |= std::mem::take(&mut self.wants);
    }

    /// How the windows are now. `now` is any clock that only goes forward.
    pub fn look(&mut self, monitors: &[Monitor], may_focus: bool, now: Duration) {
        if !std::mem::take(&mut self.expects) || !self.is_on() || self.paused {
            return;
        }
        if self.is_busy() {
            self.wants = true;
            return;
        }
        let Some(setup) = self.setup.clone() else {
            return;
        };
        (self.interrupted, self.held) = (false, false);
        self.arranging.clear();
        let mut windows = each(monitors).flat_map(|(_, workspace)| &workspace.windows);
        self.focused = windows.find(|w| w.has_focus).map(|w| w.id.clone());

        let mut entries = HashMap::new();
        for (on, workspace) in each(monitors) {
            let mut entry = self.entries.remove(&workspace.id).unwrap_or_default();
            let place = Place::Workspace {
                name: workspace.name.clone(),
                on,
            };
            let tiling = setup.tiling.at(&place);
            // It starts over once it's on again.
            if tiling.layout == Layout::Off {
                continue;
            }
            if entry.seen.as_ref() != Some(workspace) {
                let sized = Workspace {
                    width: Some(workspace.width)
                        .filter(|w| *w > 0.0)
                        .unwrap_or(on.width),
                    height: Some(workspace.height)
                        .filter(|h| *h > 0.0)
                        .unwrap_or(on.height),
                    ..workspace.clone()
                };
                self.look_at(&mut entry, &sized, &tiling, may_focus, now);
                let nothing = !self.queue.iter().any(|command| command.is_in(workspace));
                entry.seen = (nothing && !is_dragging(workspace)).then(|| workspace.clone());
            }
            self.held |= is_dragging(workspace);
            entries.insert(workspace.id.clone(), entry);
        }
        self.entries = entries;
    }

    fn look_at(
        &mut self,
        entry: &mut Entry,
        workspace: &Workspace,
        tiling: &Tiling,
        may_focus: bool,
        now: Duration,
    ) {
        let options = tiling.options();
        let before = entry.memory.as_ref();
        let Some(outcome) = tile(workspace, tiling.layout, &options, before, may_focus) else {
            return;
        };
        // An id that could be read as something else is none of GlazeWM's.
        if !outcome.memory.tiled.iter().all(|id| is_plain(id)) {
            return;
        }
        let state = (outcome.memory.tiled.clone(), outcome.memory.key.clone());
        if let Some((windows, key)) = &entry.left_alone {
            let same =
                windows.len() == state.0.len() && state.0.iter().all(|w| windows.contains(w));
            if same && *key == state.1 {
                return;
            }
            entry.left_alone = None;
        }
        if outcome.fresh {
            entry.passes.clear();
        } else if outcome.arranged {
            entry.passes.retain(|pass| now.saturating_sub(*pass) < SPAN);
            entry.passes.push_back(now);
            if entry.passes.len() > MOST_PASSES {
                let name = workspace.label();
                self.notes.push(format!(
                    "tiling: something else keeps moving the windows of workspace {name}, so they're left alone until one \
                     opens or closes, or its layout is changed or reset"
                ));
                entry.left_alone = Some(state);
                entry.passes.clear();
                return;
            }
        }
        if outcome.memory.failed && !before.is_some_and(|before| before.failed) {
            let name = workspace.label();
            self.notes.push(format!(
                "tiling: the windows of workspace {name} can't be arranged"
            ));
        }
        if outcome.arranged {
            self.arranging.push(workspace.id.clone());
        }
        entry.memory = Some(outcome.memory);
        self.queue.extend(outcome.commands);
    }

    /// The next command, once the one before has its answer.
    pub fn next(&mut self) -> Option<String> {
        if self.sent.is_some() || self.queue.is_empty() {
            return None;
        }
        if self.interrupted {
            // A move may have taken the focus, which has to be given back even then.
            let first = self.queue.pop_front();
            self.stop();
            self.wants = true;
            self.queue.extend(
                first.filter(|command| {
                    command.focus && self.focused.as_deref() == Some(&*command.id)
                }),
            );
            self.interrupted = false;
        }
        let Command { id, text, .. } = self.queue.pop_front()?;
        let text = format!("command --id {id} {text}");
        self.sent = Some(text.clone());
        Some(text)
    }

    /// What came of a command, which may not have been one of these.
    pub fn done(&mut self, asked: &str, error: Option<&str>) {
        if self.sent.as_deref() != Some(asked) {
            return;
        }
        self.sent = None;
        if error.is_some() {
            // Most likely the window is gone, so the rest is for a workspace that's different now.
            let arranging = !self.arranging.is_empty();
            self.queue.clear();
            self.arranging.clear();
            self.wants |= arranging;
        } else if self.queue.is_empty() && !std::mem::take(&mut self.arranging).is_empty() {
            // Moving a window without the focus has no event.
            self.wants = true;
        }
    }

    /// There was no answer for long.
    pub fn give_up_waiting(&mut self) {
        if self.sent.take().is_some() {
            self.notes.push(
                "tiling: GlazeWM doesn't answer, so the rest is left for the next time".into(),
            );
            self.stop();
        }
    }

    /// Leaves out what hasn't been sent.
    fn stop(&mut self) {
        self.queue.clear();
        for id in std::mem::take(&mut self.arranging) {
            if let Some(entry) = self.entries.get_mut(&id) {
                entry.memory.iter_mut().for_each(Memory::forget_try);
            }
        }
    }

    /// What to say in the log.
    pub fn notes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notes)
    }

    /// Whether someone moved the windows of a workspace, so that its layout is off until it's reset.
    pub fn is_by_hand(&self, workspace: &str) -> bool {
        let entry = self.entries.get(workspace);
        entry.is_some_and(|entry| {
            entry.left_alone.is_some() || entry.memory.as_ref().is_some_and(|m| m.by_hand)
        })
    }
}

impl Command {
    fn is_in(&self, workspace: &Workspace) -> bool {
        workspace
            .windows
            .iter()
            .any(|window| *window.id == *self.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        glaze::{self, Kind, Node},
        settings::Settings,
        tiling::{
            Axis, Spot,
            layouts::{Size, areas, plan},
            tree::{Side, Tree},
        },
    };
    use serde_json::{Value, json};

    /// Numbers that look random and are the same each time.
    struct Dice(u64);

    impl Dice {
        fn roll(&mut self, sides: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % sides as u64) as usize
        }
    }

    struct Space {
        name: String,
        monitor: usize,
        tree: Tree,
        /// Those that float, are minimized or fullscreen.
        apart: Vec<(String, Kind)>,
        /// In the order they opened.
        opened: Vec<String>,
    }

    /// A stand-in for GlazeWM: what it has, what it does with commands, and what it says.
    struct Stand {
        monitors: Vec<(f64, f64)>,
        spaces: Vec<Space>,
        focus: usize,
        events: VecDeque<Event>,
        log: Vec<String>,
        questions: usize,
        dragged: Option<String>,
        /// It does nothing with these.
        deaf: Option<&'static str>,
        /// No share gets smaller than this, as with windows of a least size.
        least: f64,
        count: usize,
    }

    impl Stand {
        fn new(monitors: &[(f64, f64)], spaces: &[(&str, usize)]) -> Self {
            let space = |(name, monitor): &(&str, usize)| Space {
                name: (*name).into(),
                monitor: *monitor,
                tree: Tree::empty(),
                apart: Vec::new(),
                opened: Vec::new(),
            };
            Self {
                monitors: monitors.to_vec(),
                spaces: spaces.iter().map(space).collect(),
                focus: 0,
                events: VecDeque::new(),
                log: Vec::new(),
                questions: 0,
                dragged: None,
                deaf: None,
                least: 0.0,
                count: 0,
            }
        }

        fn wide() -> Self {
            Self::new(&[(1920.0, 1080.0)], &[("1", 0)])
        }

        fn focused(&self) -> Option<String> {
            let id = self.spaces[self.focus].tree.focused_id()?;
            Some(id.to_string())
        }

        fn answer(&mut self) -> Vec<Monitor> {
            self.questions += 1;
            let focused = self.focused();
            let space = |(index, space): (usize, &Space)| {
                let (width, height) = self.monitors[space.monitor];
                let mine = focused.as_deref().filter(|_| index == self.focus);
                let mut tree = space.tree.told_as(space.tree.root(), (width, height), mine);
                for (id, kind) in &space.apart {
                    tree.children.push(Node::Window(glaze::Tile {
                        id: id.clone(),
                        kind: *kind,
                        ..Default::default()
                    }));
                    if *kind == Kind::Fullscreen {
                        tree.focus_order.insert(0, id.clone());
                    }
                }
                let mut windows = Vec::new();
                for tile in super::super::workspace::tiles(&tree) {
                    windows.push(glaze::Window {
                        id: tile.id.clone(),
                        handle: 0,
                        has_focus: tile.has_focus,
                    });
                }
                if let Some(dragged) = &self.dragged {
                    drag(&mut tree, dragged);
                }
                Workspace {
                    id: format!("id-{}", space.name),
                    name: space.name.clone(),
                    has_focus: index == self.focus,
                    windows,
                    tree,
                    width,
                    height,
                    ..Workspace::default()
                }
            };
            let monitor = |(index, (width, height)): (usize, &(f64, f64))| {
                let all = self.spaces.iter().enumerate();
                Monitor {
                    device_name: format!("D{index}"),
                    width: *width,
                    height: *height,
                    workspaces: all.filter(|(_, s)| s.monitor == index).map(space).collect(),
                }
            };
            self.monitors.iter().enumerate().map(monitor).collect()
        }

        fn open(&mut self, space: usize) -> String {
            self.count += 1;
            let id = format!("w{}", self.count);
            self.spaces[space].tree.open(id.as_str().into());
            self.spaces[space].opened.push(id.clone());
            self.focus = space;
            self.events.push_back(Event::Windows);
            self.events.push_back(Event::Focus(Some(id.clone())));
            id
        }

        fn close(&mut self, space: usize, id: &str) {
            let space = &mut self.spaces[space];
            space.tree.close(id);
            space.apart.retain(|(other, _)| other != id);
            space.opened.retain(|other| other != id);
            self.events.push_back(Event::Windows);
            let focused = self.focused();
            self.events.push_back(Event::Focus(focused));
        }

        fn click(&mut self, space: usize, id: &str) {
            self.focus = space;
            self.spaces[space].tree.click(id);
            self.events.push_back(Event::Focus(Some(id.into())));
        }

        /// Someone moves a window with a key.
        fn shove(&mut self, id: &str, axis: Axis, side: Side) {
            for space in &mut self.spaces {
                space.tree.step(&id.into(), axis, side);
            }
            self.events.push_back(Event::Other);
        }

        fn carry_out(&mut self, text: &str) -> Result<(), String> {
            self.log.push(text.into());
            let mut words = text.split(' ');
            let mut word = || words.next().unwrap_or_default();
            assert_eq!([word(), word()], ["command", "--id"]);
            let id = word();
            let does = word();
            let (_, how) = (word(), word());
            let at = self.spaces.iter().position(|s| s.tree.find(id).is_some());
            let Some(at) = at else {
                return Err(format!("No container with ID {id}"));
            };
            if self.deaf == Some(does) {
                return Ok(());
            }
            let space = &mut self.spaces[at];
            match does {
                "move" => {
                    let (axis, side) = match how {
                        "left" => (Axis::Horizontal, Side::Start),
                        "right" => (Axis::Horizontal, Side::End),
                        "up" => (Axis::Vertical, Side::Start),
                        _ => (Axis::Vertical, Side::End),
                    };
                    let moved = space.tree.step(&id.into(), axis, side);
                    assert!(moved || self.deaf.is_some(), "off the edge: {text}");
                    if self.focused().as_deref() == Some(id) {
                        self.events.push_back(Event::Other);
                    }
                }
                "set-tiling-direction" => {
                    let axis = match text.rsplit(' ').next() {
                        Some("horizontal") => Axis::Horizontal,
                        _ => Axis::Vertical,
                    };
                    space.tree.aim(&id.into(), axis);
                    self.events.push_back(Event::Direction);
                }
                "size" => {
                    let axis = if text.contains("--width") {
                        Axis::Horizontal
                    } else {
                        Axis::Vertical
                    };
                    let percent: f64 = how.trim_end_matches('%').parse().unwrap();
                    space
                        .tree
                        .size_to(id, axis, (percent / 100.0).max(self.least));
                    self.events.push_back(Event::Resized);
                }
                "focus" => {
                    assert_eq!(how, id);
                    self.click(at, id);
                }
                other => panic!("{other} is no command it should use"),
            }
            Ok(())
        }
    }

    fn drag(split: &mut glaze::Split, id: &str) {
        for node in &mut split.children {
            match node {
                Node::Window(tile) => tile.dragged |= tile.id == id,
                Node::Split(split) => drag(split, id),
            }
        }
    }

    fn setup(tiling: Value) -> Setup {
        let (settings, ignored) = Settings::read(&json!({ "tiling": tiling }).to_string());
        assert!(ignored.is_empty(), "{ignored:?}");
        Setup {
            tiling: settings.tiling,
            live: true,
        }
    }

    fn engine(tiling: Value) -> Engine {
        let mut engine = Engine::default();
        engine.set(Some(setup(tiling)));
        engine
    }

    /// Does what whoever has the connection does, until nothing is left to do. `during` happens before each command. Gives
    /// the commands.
    fn settle(
        engine: &mut Engine,
        stand: &mut Stand,
        now: u64,
        mut during: impl FnMut(&mut Stand, usize),
    ) -> Vec<String> {
        let (start, asked) = (stand.log.len(), stand.questions);
        loop {
            while let Some(event) = stand.events.pop_front() {
                engine.hear(&event);
            }
            if let Some(command) = engine.next() {
                during(stand, stand.log.len() - start);
                let result = stand.carry_out(&command);
                engine.done(&command, result.err().as_deref());
            } else if engine.wants() {
                engine.asked();
                let monitors = stand.answer();
                engine.look(&monitors, true, Duration::from_millis(now));
                assert!(
                    stand.questions - asked < 60,
                    "it goes on asking: {:#?}",
                    stand.log
                );
            } else if !engine.is_busy() {
                break;
            }
            assert!(
                stand.log.len() - start < 400,
                "it goes on: {:#?}",
                stand.log
            );
        }
        stand.log[start..].to_vec()
    }

    fn quiet(_: &mut Stand, _: usize) {}

    /// Whether the windows of a workspace are where the layout has them, in this order.
    fn assert_placed(stand: &mut Stand, at: usize, tiling: &Tiling, order: Option<&[String]>) {
        let monitors = stand.answer();
        let name = stand.spaces[at].name.clone();
        let (on, workspace) = crate::tiling::find(&monitors, &format!("id-{name}")).unwrap();
        let tiling = tiling.at(&Place::Workspace { name, on });
        let now = areas(workspace);
        if now.is_empty() {
            return;
        }
        let area = Size {
            width: on.width,
            height: on.height,
        };
        let wanted = plan(tiling.layout, now.len(), &tiling.options(), area);
        for area in wanted.areas() {
            let near = |a: f64, b: f64| (a - b).abs() < 0.025;
            let there = now.iter().find(|one| {
                near(one.x, area.x)
                    && near(one.y, area.y)
                    && near(one.width, area.width)
                    && near(one.height, area.height)
            });
            let there = there.unwrap_or_else(|| {
                panic!(
                    "nothing at {area:?} of {:?}: {now:#?}\n{:#?}",
                    tiling.layout, stand.log
                )
            });
            if let Some(order) = order {
                assert_eq!(there.window, order[*area.window], "{:?}", tiling.layout);
            }
        }
    }

    const LAYOUTS: [&str; 7] = [
        "dwindle", "spiral", "master", "center", "columns", "rows", "grid",
    ];

    /// Windows open, close, get the focus and float at random, on two monitors and three workspaces, sometimes several at
    /// once or in the middle of moving others.
    #[test]
    fn every_layout_settles_whatever_opens_and_closes() {
        let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
        for layout in LAYOUTS {
            let (mut opened, mut total, mut worst) = (0, 0, 0);
            for round in 0..12 {
                let tiling = json!({
                    "layout": layout,
                    "splitByRatio": round % 3 != 2,
                    "master": {"count": 1 + round % 3, "side": (["auto", "right", "bottom"][round % 3]), "size": 40 + round},
                    "forceLayout": round % 4 == 3,
                    "newWindows": (["last", "first"][round / 6]),
                });
                let mut engine = engine(tiling.clone());
                let tiling = setup(tiling).tiling;
                let mut stand = Stand::new(
                    &[(1920.0, 1080.0), (1080.0, 1920.0)],
                    &[("1", 0), ("2", 1), ("3", 0)],
                );
                for step in 0..30 {
                    let at = dice.roll(3);
                    let there = stand.spaces[at].opened.clone();
                    let some = (!there.is_empty()).then(|| there[dice.roll(there.len())].clone());
                    let mut opening = false;
                    match (dice.roll(8), some) {
                        (0..=2, _) | (_, None) if there.len() < 9 => {
                            stand.open(at);
                            opening = true;
                        }
                        (3, _) if there.len() < 7 => {
                            stand.open(at);
                            stand.open(at);
                            // Of two at once, the left one is first either way.
                            if round >= 6 {
                                stand.spaces[at].opened.swap(there.len(), there.len() + 1);
                            }
                        }
                        (4 | 5, Some(id)) => stand.close(at, &id),
                        (_, Some(id)) => stand.click(at, &id),
                        _ => {}
                    }
                    let late = dice.roll(6);
                    let commands =
                        settle(&mut engine, &mut stand, step * 20_000, |stand, count| {
                            if late == 0 && count == 1 && stand.spaces[at].opened.len() < 9 {
                                stand.open(at);
                            }
                        });
                    if opening && late != 0 {
                        opened += 1;
                        total += commands.len();
                        worst = worst.max(commands.len());
                    }
                    for at in 0..3 {
                        let mut order = stand.spaces[at].opened.clone();
                        if round >= 6 {
                            order.reverse();
                        }
                        assert_placed(&mut stand, at, &tiling, Some(&order));
                    }
                    assert_eq!(engine.notes(), [""; 0]);
                    // It's done: another look finds nothing.
                    stand.events.push_back(Event::Other);
                    assert_eq!(
                        settle(&mut engine, &mut stand, step * 20_000, quiet),
                        [""; 0]
                    );
                }
            }
            println!(
                "{layout}: {:.1} commands for a new window, {worst} at most",
                f64::from(total as u32) / f64::from(opened)
            );
            assert!(worst <= 40, "{layout}: {worst}");
        }
    }

    #[test]
    fn a_layout_that_is_changed_moves_everything_at_once() {
        for from in LAYOUTS {
            for to in LAYOUTS {
                for count in [2, 5, 8] {
                    let mut stand = Stand::wide();
                    let mut engine = engine(json!({ "layout": from }));
                    for _ in 0..count {
                        stand.open(0);
                        settle(&mut engine, &mut stand, 0, quiet);
                    }
                    let next = setup(json!({ "layout": to }));
                    engine.set(Some(next.clone()));
                    let focused = stand.focused();
                    let commands = settle(&mut engine, &mut stand, 0, quiet);
                    let order = stand.spaces[0].opened.clone();
                    assert_placed(&mut stand, 0, &next.tiling, Some(&order));
                    assert!(commands.len() <= 6 * count, "{from} to {to}: {commands:#?}");
                    assert_eq!(stand.focused(), focused);
                }
            }
        }
    }

    #[test]
    fn off_and_paused_say_nothing_at_all() {
        let mut stand = Stand::wide();
        let mut engine = Engine::default();
        stand.open(0);
        stand.open(0);
        assert_eq!(settle(&mut engine, &mut stand, 0, quiet), [""; 0]);
        assert_eq!(stand.questions, 0);
        engine.set(Some(setup(json!({"layout": "rows"}))));
        engine.pause(true);
        assert_eq!(settle(&mut engine, &mut stand, 0, quiet), [""; 0]);
        engine.pause(false);
        assert_eq!(settle(&mut engine, &mut stand, 0, quiet).len(), 1);
        // Turned off in the middle, it stops there.
        engine.set(Some(setup(
            json!({"layout": "columns", "newWindows": "first"}),
        )));
        engine.asked();
        engine.look(&stand.answer(), true, Duration::ZERO);
        let first = engine.next().unwrap();
        engine.set(None);
        engine.done(&first, None);
        assert_eq!((engine.next(), engine.is_busy()), (None, false));
        // An exception that's off is left alone too, and starts over once it isn't.
        let off = setup(json!({"layout": "rows", "workspaces": {"1": "off"}}));
        engine.set(Some(off));
        assert_eq!(settle(&mut engine, &mut stand, 0, quiet), [""; 0]);
    }

    #[test]
    fn windows_moved_by_hand_stay_until_reset() {
        let mut stand = Stand::wide();
        let tiling = json!({"layout": "master"});
        let mut engine = engine(tiling.clone());
        let ids: Vec<_> = (0..4).map(|_| stand.open(0)).collect();
        settle(&mut engine, &mut stand, 0, quiet);
        // To where the layout has a place for it, it only changes the order.
        stand.shove(&ids[2], Axis::Vertical, Side::Start);
        settle(&mut engine, &mut stand, 0, quiet);
        assert!(!engine.is_by_hand("id-1"));
        let order = [0, 2, 1, 3].map(|at| ids[at].clone());
        assert_placed(&mut stand, 0, &setup(tiling.clone()).tiling, Some(&order));
        // Anywhere else, the layout is off here.
        stand.shove(&ids[3], Axis::Horizontal, Side::End);
        let moves =
            |commands: Vec<String>| commands.iter().filter(|c| c.contains(" move ")).count();
        assert_eq!(moves(settle(&mut engine, &mut stand, 0, quiet)), 0);
        assert!(engine.is_by_hand("id-1"));
        stand.open(0);
        assert_eq!(moves(settle(&mut engine, &mut stand, 0, quiet)), 0);
        engine.reset("id-1");
        assert!(moves(settle(&mut engine, &mut stand, 0, quiet)) > 0);
        assert!(!engine.is_by_hand("id-1"));
        assert_placed(&mut stand, 0, &setup(tiling).tiling, None);
    }

    #[test]
    fn forced_windows_go_back_and_sizes_too() {
        let mut stand = Stand::wide();
        let tiling = json!({"layout": "columns", "forceLayout": true});
        let mut engine = engine(tiling.clone());
        let ids: Vec<_> = (0..3).map(|_| stand.open(0)).collect();
        settle(&mut engine, &mut stand, 0, quiet);
        stand.shove(&ids[0], Axis::Vertical, Side::End);
        settle(&mut engine, &mut stand, 0, quiet);
        assert_placed(&mut stand, 0, &setup(tiling.clone()).tiling, Some(&ids));
        stand.spaces[0].tree.size_to(&ids[0], Axis::Horizontal, 0.6);
        stand.events.push_back(Event::Resized);
        settle(&mut engine, &mut stand, 0, quiet);
        assert_placed(&mut stand, 0, &setup(tiling).tiling, Some(&ids));
    }

    #[test]
    fn sizes_set_by_hand_outlast_a_window_that_comes_and_goes() {
        let mut stand = Stand::wide();
        let mut engine = engine(json!({"layout": "master"}));
        for _ in 0..3 {
            stand.open(0);
            settle(&mut engine, &mut stand, 0, quiet);
        }
        stand.spaces[0].tree.size_to("w1", Axis::Horizontal, 0.7);
        stand.events.push_back(Event::Resized);
        settle(&mut engine, &mut stand, 0, quiet);
        let master = |stand: &mut Stand| areas(&stand.answer()[0].workspaces[0])[0].width;
        let late = stand.open(0);
        settle(&mut engine, &mut stand, 0, quiet);
        assert!((master(&mut stand) - 0.7).abs() < 0.02);
        stand.close(0, &late);
        settle(&mut engine, &mut stand, 0, quiet);
        assert!((master(&mut stand) - 0.7).abs() < 0.02);
    }

    #[test]
    fn who_keeps_moving_windows_back_wins_and_it_is_said_once() {
        let mut stand = Stand::wide();
        let mut engine = engine(json!({"layout": "columns", "forceLayout": true}));
        for _ in 0..3 {
            stand.open(0);
        }
        settle(&mut engine, &mut stand, 0, quiet);
        // It turns the windows into rows whenever they aren't.
        let mut fights = 0;
        for time in 0..40 {
            if stand.answer()[0].workspaces[0].tree.direction == Some(Axis::Horizontal) {
                stand.spaces[0].tree = Tree::empty();
                for id in ["w1", "w2", "w3"] {
                    stand.spaces[0].tree.aim(&"w1".into(), Axis::Vertical);
                    stand.spaces[0].tree.open(id.into());
                }
                stand.events.push_back(Event::Other);
                fights += 1;
            }
            settle(&mut engine, &mut stand, time * 100, quiet);
        }
        assert_eq!((fights, engine.notes().len()), (MOST_PASSES + 1, 1));
        // A new window is a new start.
        stand.open(0);
        assert!(!settle(&mut engine, &mut stand, 5000, quiet).is_empty());
    }

    #[test]
    fn it_gives_up_on_what_glazewm_will_not_do() {
        for deaf in ["move", "size", "set-tiling-direction"] {
            for force in [false, true] {
                let mut stand = Stand::wide();
                stand.deaf = Some(deaf);
                let mut engine = engine(json!({"layout": "master", "forceLayout": force}));
                for _ in 0..4 {
                    stand.open(0);
                }
                let commands = settle(&mut engine, &mut stand, 0, quiet);
                assert!(commands.len() < 40, "{deaf}: {commands:#?}");
                let mut later = 0;
                for time in 1..20 {
                    stand.events.push_back(Event::Other);
                    later += settle(&mut engine, &mut stand, time * 1000, quiet).len();
                }
                assert!(later <= 20, "{deaf} {force}: {later} {:#?}", stand.log);
                assert!(engine.notes().len() <= 1);
            }
        }
        // Windows that don't get as small as the layout has them.
        let mut stand = Stand::wide();
        stand.least = 0.45;
        let mut engine = engine(json!({"layout": "columns", "forceLayout": true}));
        for _ in 0..4 {
            stand.open(0);
        }
        stand.spaces[0].tree.size_to("w1", Axis::Horizontal, 0.7);
        settle(&mut engine, &mut stand, 0, quiet);
        for time in 1..20 {
            stand.events.push_back(Event::Resized);
            let commands = settle(&mut engine, &mut stand, time * 1000, quiet);
            assert_eq!(commands, [""; 0], "{time}");
        }
    }

    #[test]
    fn a_window_that_closes_or_the_focus_that_moves_stops_what_is_under_way() {
        let mut stand = Stand::wide();
        let mut engine = engine(json!({"layout": "rows"}));
        for _ in 0..5 {
            stand.open(0);
            settle(&mut engine, &mut stand, 0, quiet);
        }
        let grid = setup(json!({"layout": "grid"}));
        engine.set(Some(grid.clone()));
        settle(&mut engine, &mut stand, 0, |stand, count| {
            if count == 1 {
                stand.close(0, "w4");
            }
        });
        let order = stand.spaces[0].opened.clone();
        assert_placed(&mut stand, 0, &grid.tiling, Some(&order));
        // Someone who clicks all the time isn't fought either: the focus stays where they put it.
        engine.set(Some(setup(json!({"layout": "columns"}))));
        settle(&mut engine, &mut stand, 0, |stand, count| {
            if count < 5 {
                stand.click(0, ["w1", "w2"][count % 2]);
            }
        });
        assert!(["w1", "w2"].contains(&stand.focused().unwrap().as_str()));
        assert_placed(
            &mut stand,
            0,
            &setup(json!({"layout": "columns"})).tiling,
            Some(&order),
        );
    }

    #[test]
    fn windows_that_float_or_fill_the_screen_have_no_part_in_it() {
        let mut stand = Stand::wide();
        let tiling = json!({"layout": "columns"});
        let mut engine = engine(tiling.clone());
        for _ in 0..3 {
            stand.open(0);
        }
        settle(&mut engine, &mut stand, 0, quiet);
        for kind in [Kind::Floating, Kind::Minimized] {
            stand.spaces[0].tree.close("w2");
            stand.spaces[0].apart.push(("w2".into(), kind));
            stand.events.push_back(Event::Other);
            settle(&mut engine, &mut stand, 0, quiet);
            let two = ["w1", "w3"].map(str::to_owned);
            assert_placed(&mut stand, 0, &setup(tiling.clone()).tiling, Some(&two));
            // It has its place back.
            stand.spaces[0].apart.clear();
            stand.spaces[0].tree.click("w3");
            stand.spaces[0].tree.open("w2".into());
            stand.events.push_back(Event::Other);
            settle(&mut engine, &mut stand, 0, quiet);
            let all = ["w1", "w2", "w3"].map(str::to_owned);
            assert_placed(&mut stand, 0, &setup(tiling.clone()).tiling, Some(&all));
        }
        // While one is fullscreen or dragged, nothing moves under it.
        stand.spaces[0].apart.push(("w9".into(), Kind::Fullscreen));
        stand.shove("w1", Axis::Vertical, Side::Start);
        engine.set(Some(setup(json!({"layout": "rows"}))));
        assert_eq!(settle(&mut engine, &mut stand, 0, quiet), [""; 0]);
        stand.spaces[0].apart.clear();
        stand.dragged = Some("w1".into());
        stand.events.push_back(Event::Other);
        assert_eq!(settle(&mut engine, &mut stand, 0, quiet), [""; 0]);
        assert!(engine.is_held());
        stand.dragged = None;
        engine.stir();
        assert!(!settle(&mut engine, &mut stand, 0, quiet).is_empty());
        assert!(!engine.is_held());
    }

    #[test]
    fn workspaces_follow_their_monitor_and_glazewm_can_start_again() {
        let mut stand = Stand::new(&[(1920.0, 1080.0), (1080.0, 1920.0)], &[("1", 0), ("2", 1)]);
        let tiling = json!({"layout": "columns", "monitors": {"vertical": "rows"}});
        let mut engine = engine(tiling.clone());
        for at in [0, 0, 0, 1, 1] {
            stand.open(at);
        }
        settle(&mut engine, &mut stand, 0, quiet);
        let tiling = setup(tiling).tiling;
        let placed = |stand: &mut Stand| {
            for at in 0..stand.spaces.len() {
                let order = stand.spaces[at].opened.clone();
                assert_placed(stand, at, &tiling, Some(&order));
            }
        };
        placed(&mut stand);
        stand.spaces[0].monitor = 1;
        stand.events.push_back(Event::Other);
        settle(&mut engine, &mut stand, 0, quiet);
        placed(&mut stand);
        // Its monitor is gone, and all of them for a moment.
        for space in &mut stand.spaces {
            space.monitor = 0;
        }
        stand.monitors.truncate(1);
        stand.events.push_back(Event::Other);
        settle(&mut engine, &mut stand, 0, quiet);
        placed(&mut stand);
        engine.hear(&Event::Other);
        engine.asked();
        engine.look(&[], true, Duration::ZERO);
        assert!(!engine.is_busy());
        // In the middle of something, GlazeWM is gone. The new one has other windows.
        engine.set(Some(setup(json!({"layout": "rows"}))));
        engine.asked();
        engine.look(&stand.answer(), true, Duration::ZERO);
        assert!(engine.next().is_some());
        engine.restart();
        assert!(!engine.is_busy());
        let mut stand = Stand::wide();
        stand.count = 50;
        for _ in 0..3 {
            stand.open(0);
        }
        settle(&mut engine, &mut stand, 0, quiet);
        let order = stand.spaces[0].opened.clone();
        assert_placed(
            &mut stand,
            0,
            &setup(json!({"layout": "rows"})).tiling,
            Some(&order),
        );
    }

    #[test]
    fn no_answer_is_waited_for_only_once() {
        let mut stand = Stand::wide();
        let mut engine = engine(json!({"layout": "rows"}));
        for _ in 0..3 {
            stand.open(0);
        }
        engine.asked();
        engine.look(&stand.answer(), true, Duration::ZERO);
        let first = engine.next().unwrap();
        assert_eq!(engine.next(), None);
        engine.give_up_waiting();
        assert!(!engine.is_busy() && engine.notes().len() == 1);
        engine.done(&first, None);
        assert!(!engine.wants());
        stand.events.push_back(Event::Other);
        settle(&mut engine, &mut stand, 0, quiet);
        assert_placed(
            &mut stand,
            0,
            &setup(json!({"layout": "rows"})).tiling,
            None,
        );
    }

    #[test]
    fn smart_split_only_aims_by_shape() {
        let mut stand = Stand::wide();
        let mut engine = engine(json!({"layout": "smart"}));
        for _ in 0..4 {
            stand.open(0);
            let commands = settle(&mut engine, &mut stand, 0, quiet);
            assert!(
                commands
                    .iter()
                    .all(|c| c.contains(" set-tiling-direction "))
            );
            assert!(commands.len() <= 2, "{commands:#?}");
        }
        let areas = areas(&stand.answer()[0].workspaces[0]);
        let narrowest = areas.iter().map(|a| a.width).fold(1.0, f64::min);
        assert_eq!((areas.len(), narrowest), (4, 0.25));
    }

    #[test]
    fn a_monitor_without_a_size_changes_nothing() {
        assert_eq!(Spot::default().shape(), None);
    }
}
