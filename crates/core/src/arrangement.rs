//! Which section is in which group, and how many groups there are on the left, in the center and on the right.

use crate::settings::Item;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};
use serde_json::{Map, Value, json};
use std::ops::Range;

/// As many as there are sections, as there are no empty ones.
pub fn most_groups() -> usize {
    Item::all().len()
}

/// The groups at one side of the bar, each with its sections in order.
///
/// In the file that's a list of lists, or `null` for none. A plain list of sections in every part is how it was while there
/// were always three groups; see `from_before`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part(pub Vec<Vec<Item>>);

impl Serialize for Part {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        if self.0.is_empty() {
            to.serialize_none()
        } else {
            self.0.serialize(to)
        }
    }
}

impl<'de> Deserialize<'de> for Part {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        match in_groups(Value::deserialize(from)?) {
            Value::Null => Ok(Self::default()),
            groups @ Value::Array(_) => serde_json::from_value(groups)
                .map(Self)
                .map_err(Error::custom),
            _ => Err(Error::custom("it has to be a list of groups, or null")),
        }
    }
}

/// A plain list of sections as the one group it is, and an empty one as no group.
fn in_groups(part: Value) -> Value {
    match part {
        Value::Array(list) if list.is_empty() => Value::Null,
        Value::Array(list) if !list.iter().any(Value::is_array) => json!([list]),
        other => other,
    }
}

/// What someone sets for all sides, or one of them, so that it can't be taken for something from before.
pub fn written(path: &str, value: Value) -> Value {
    match value {
        Value::Object(sides) if path == "arrangement" => sides
            .into_iter()
            .map(|(side, part)| (side, in_groups(part)))
            .collect(),
        value if path.starts_with("arrangement.") => in_groups(value),
        value => value,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Center,
    Right,
}

impl Side {
    pub const ALL: [Self; 3] = [Self::Left, Self::Center, Self::Right];
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Arrangement {
    pub left: Part,
    pub middle: Part,
    pub right: Part,
}

impl Default for Arrangement {
    fn default() -> Self {
        Self::of(three().into(), [0, 3, 0])
    }
}

/// The groups there are at first, and what was in the three there used to be.
fn three() -> [Vec<Item>; 3] {
    // What can be one piece with what's always there is beside that from the start.
    let is_always = |item: &Item| item.widget().is_some_and(|spec| spec.always);
    let joins = |item: &Item| {
        let spec = item.widget().filter(|spec| spec.on_at_first);
        let with = spec
            .and_then(|spec| spec.joins)
            .and_then(|joins| Item::named(joins.with));
        with.is_some_and(|with| is_always(&with))
    };
    let is_first = |item: &Item| item.widget().is_some_and(|spec| spec.first);
    let (first, others): (Vec<_>, Vec<_>) = Item::all().iter().partition(|item| is_first(item));
    let mut second: Vec<_> = Item::all().iter().copied().filter(is_always).collect();
    second.extend(Item::all().iter().filter(|item| joins(item)));
    let rest = others
        .into_iter()
        .filter(|item| !second.contains(item))
        .collect();
    [first, second, rest]
}

/// The same settings in a file from when the map of the windows and the home button were sections of their own. Now they're
/// with the workspaces and the clock.
pub fn without_gone(mut given: Map<String, Value>) -> Map<String, Value> {
    let is_gone = |value: &Value| value == "tiling" || value == "home";
    if let Some(Value::Object(sections)) = given.get_mut("sections")
        && sections.remove("tiling") == Some(json!(false))
        && let Value::Object(workspaces) = given.entry("workspaces").or_insert_with(|| json!({}))
    {
        workspaces.entry("showLayout").or_insert(json!(false));
    }
    if let Some(Value::Object(sections)) = given.get_mut("sections") {
        sections.remove("home");
    }
    if let Some(Value::Object(bar)) = given.get_mut("bar") {
        bar.remove("tips");
    }
    // Glass with nothing behind it was much the same as none.
    if let Some(Value::Object(glass)) = given.get_mut("glass")
        && glass.get("backdrop") == Some(&json!("solid"))
    {
        glass.remove("backdrop");
        given.insert("skin".into(), json!("solid"));
    }
    if let Some(Value::Object(keys)) = given.get_mut("keys")
        && let Some(home) = keys.remove("openHome").filter(|key| *key != json!(""))
    {
        let free = |key: Option<&Value>| key.is_none_or(|key| key.is_null() || *key == json!(""));
        if free(keys.get("openCalendar")) {
            keys.insert("openCalendar".into(), home);
        }
    }
    if let Some(Value::Object(bar)) = given.get_mut("bar") {
        if bar.get("pinToCenter").is_some_and(is_gone) {
            bar.remove("pinToCenter");
        }
        if let Some(Value::Array(only)) = bar.get_mut("primaryMonitorOnly") {
            only.retain(|item| !is_gone(item));
        }
    }
    if let Some(Value::Object(sides)) = given.get_mut("arrangement") {
        for side in sides.values_mut().filter_map(Value::as_array_mut) {
            side.retain(|item| {
                !is_gone(item)
                    && !(item
                        .as_array()
                        .is_some_and(|all| !all.is_empty() && all.iter().all(is_gone)))
            });
            for group in side.iter_mut().filter_map(Value::as_array_mut) {
                group.retain(|item| !is_gone(item));
            }
        }
    }
    given
}

/// The same settings in a file from before each side had a number of groups. There were always three: left, middle and right.
/// `bar.groupPlacement` put them at the sides and in the center, or next to each other at `bar.islandsPosition`. Also says
/// what's wrong with it. None for any other file.
pub fn from_before(given: &Map<String, Value>) -> Option<(Map<String, Value>, Vec<String>)> {
    const PARTS: [&str; 3] = ["left", "middle", "right"];
    let mut now = given.clone();
    let mut old = |key: &str, known: &[&str]| {
        let bar = now.get_mut("bar")?.as_object_mut()?;
        let value = bar.get(key)?.as_str()?.to_owned();
        known.contains(&value.as_str()).then(|| bar.remove(key))?;
        Some(value)
    };
    let placement = old("groupPlacement", &["islands", "spread"]);
    let position = old("islandsPosition", &["left", "center", "right"]);
    let given = given.get("arrangement").and_then(Value::as_object);
    let part = |name: &str| given.and_then(|given| given.get(name));
    let is_new = |part: &Value| match part {
        Value::Array(list) => list.iter().any(Value::is_array),
        other => other.is_null(),
    };
    let there: Vec<_> = PARTS.into_iter().filter_map(part).collect();
    if there.iter().any(|part| is_new(part))
        || (there.is_empty() && placement.is_none() && position.is_none())
    {
        return None;
    }

    let home = three();
    let (mut groups, mut problems) = (home.clone(), Vec::new());
    for (group, name) in groups.iter_mut().zip(PARTS) {
        match part(name).map(|part| serde_json::from_value(part.clone())) {
            Some(Ok(items)) => *group = items,
            Some(Err(error)) => problems.push(format!("arrangement.{name}: {error}")),
            None => {}
        }
    }
    // Each section once, and those that are missing at the end of the group they were in at first.
    let mut seen = Vec::new();
    for group in &mut groups {
        group.retain(|item| {
            let new = !seen.contains(item);
            seen.push(*item);
            new
        });
    }
    for (group, home) in groups.iter_mut().zip(home) {
        let missing = |item: &Item| !seen.contains(item);
        group.extend(home.into_iter().filter(missing));
    }

    let counts = match (placement.as_deref(), position.as_deref()) {
        (Some("spread"), _) => [1; 3],
        (_, Some("left")) => [3, 0, 0],
        (_, Some("right")) => [0, 0, 3],
        _ => [0, 3, 0],
    };
    // Only what was in the middle one could be in the exact center, and now everything in the center part can.
    if counts[1] == 3
        && let Some(Value::Object(bar)) = now.get_mut("bar")
        && let Some(pinned) = bar.get("pinToCenter")
        && [0, 2]
            .iter()
            .any(|at| groups[*at].iter().any(|item| json!(item) == *pinned))
    {
        bar.remove("pinToCenter");
    }
    let sides = json!(Arrangement::of(groups.into(), counts));
    match (now.get_mut("arrangement"), sides) {
        (Some(Value::Object(before)), Value::Object(sides)) => before.extend(sides),
        (_, sides) => {
            now.insert("arrangement".into(), sides);
        }
    }
    Some((now, problems))
}

impl Arrangement {
    fn parts(&self) -> [&Part; 3] {
        [&self.left, &self.middle, &self.right]
    }

    /// How many groups each part has.
    pub fn counts(&self) -> [usize; 3] {
        self.parts().map(|part| part.0.len())
    }

    /// How many groups there are at a side.
    pub fn count(&self, side: Side) -> usize {
        self.at(side).len()
    }

    pub fn total(&self) -> usize {
        self.counts().iter().sum()
    }

    /// Which groups are at a side, counted from the left.
    pub fn at(&self, side: Side) -> Range<usize> {
        let [left, middle, right] = self.counts();
        match side {
            Side::Left => 0..left,
            Side::Center => left..left + middle,
            Side::Right => left + middle..left + middle + right,
        }
    }

    /// Those at the left, in the center and at the right.
    pub fn sides(&self) -> [Range<usize>; 3] {
        Side::ALL.map(|side| self.at(side))
    }

    /// The group in the middle of the center part, or of all if there's none.
    pub fn middle(&self) -> usize {
        let center = self.at(Side::Center);
        if center.is_empty() {
            self.total().saturating_sub(1) / 2
        } else {
            (center.start + center.end - 1) / 2
        }
    }

    /// All groups from the left, with each section once, where it's first given. One that's missing goes beside the one it's
    /// next to at first, so that nothing can get lost. The power button is the last thing on the bar then, and the limits are
    /// before it, as in files from before them nothing else should move.
    pub fn groups(&self) -> Vec<Vec<Item>> {
        let mut seen = Vec::new();
        let mut groups: Vec<Vec<Item>> = self.parts().map(|part| &part.0[..]).concat();
        for group in &mut groups {
            group.retain(|item| {
                let new = !seen.contains(item);
                seen.push(*item);
                new
            });
        }
        if groups.is_empty() {
            groups.push(Vec::new());
        }
        let mut before = None;
        for item in three().concat() {
            if !seen.contains(&item) {
                let last = || {
                    let group = groups.iter().rposition(|group| !group.is_empty())?;
                    Some((group, groups[group].len() - 1))
                };
                let beside = before.and_then(|before| find(&groups, before));
                let place = match item {
                    _ if item == Item::Gear || item.stays_last() => last(),
                    // A new widget, that is: one that was always there goes beside its neighbour like any section.
                    // Limits came after files were first written, so it's new to them too.
                    _ if item.widget().is_some_and(|spec| {
                        !(spec.on_at_first || spec.was_there) || spec.name == "limits"
                    }) =>
                    {
                        match groups.iter().enumerate().find_map(|(at, group)| {
                            Some((at, group.iter().position(|one| one.stays_last())?))
                        }) {
                            Some((group, index)) => {
                                groups[group].insert(index, item);
                                before = Some(item);
                                continue;
                            }
                            None => last(),
                        }
                    }
                    _ => beside,
                };
                let (group, index) = place.map_or((0, 0), |(group, index)| (group, index + 1));
                groups[group].insert(index, item);
            }
            before = Some(item);
        }
        groups
    }

    /// These groups, with so many in each part, but for empty ones.
    fn of(groups: Vec<Vec<Item>>, [left, middle, _]: [usize; 3]) -> Self {
        let mut groups = groups.into_iter();
        let mut part = |count| {
            let some = groups.by_ref().take(count);
            Part(some.filter(|items| !items.is_empty()).collect())
        };
        Self {
            left: part(left),
            middle: part(middle),
            right: part(usize::MAX),
        }
    }

    /// Whether it looks the same on the bar, whatever way it's written.
    pub fn is_like(&self, other: &Self) -> bool {
        self.counts() == other.counts() && self.groups() == other.groups()
    }

    /// With a section in each place it can have, from the left: anywhere in a group, and in one of its own before, between
    /// and after them.
    pub fn with_everywhere(&self, item: Item) -> Vec<Self> {
        let groups = self.groups();
        let sides = self.sides().map(|side| {
            let mut side = groups[side].to_vec();
            side.iter_mut()
                .for_each(|group| group.retain(|other| *other != item));
            side.retain(|group| !group.is_empty());
            side
        });
        let mut all = Vec::new();
        for (side, there) in sides.iter().enumerate() {
            let mut add = |now: Vec<Vec<Item>>| {
                let mut sides = sides.clone();
                sides[side] = now;
                let [left, middle, right] = sides.map(Part);
                all.push(Self {
                    left,
                    middle,
                    right,
                });
            };
            for number in 0..=there.len() {
                let mut own = there.clone();
                own.insert(number, vec![item]);
                add(own);
                for at in 0..=there.get(number).map_or(0, Vec::len) {
                    let mut joined = there.clone();
                    if let Some(group) = joined.get_mut(number) {
                        group.insert(at, item);
                        add(joined);
                    }
                }
            }
        }
        all
    }

    /// With one section right after another, wherever that is.
    pub fn glued(&self, [first, second]: [Item; 2]) -> Self {
        let mut groups = self.groups();
        if let Some((group, at)) = find(&groups, second) {
            groups[group].remove(at);
        }
        if let Some((group, at)) = find(&groups, first) {
            groups[group].insert(at + 1, second);
        }
        Self::of(groups, self.counts())
    }

    /// With a section one place further on, or back. Past the end of a group it gets one of its own.
    pub fn nudged(&self, item: Item, on: bool) -> Self {
        let mut all = self.with_everywhere(item);
        let now = all.iter().position(|one| one.is_like(self));
        let next = now.and_then(|now| {
            if on {
                Some(now + 1)
            } else {
                now.checked_sub(1)
            }
        });
        match next.filter(|next| *next < all.len()) {
            Some(next) => all.swap_remove(next),
            None => self.clone(),
        }
    }

    /// With a section moved before the one at `index` of a group, as counted before it moved.
    pub fn moved(&self, item: Item, group: usize, index: usize) -> Self {
        let mut groups = self.groups();
        let mut index = index;
        if let Some((from, at)) = find(&groups, item) {
            groups[from].remove(at);
            if from == group && at < index {
                index -= 1;
            }
        }
        let last = groups.len() - 1;
        let items = &mut groups[group.min(last)];
        items.insert(index.min(items.len()), item);
        Self::of(groups, self.counts())
    }

    /// With a group at a side, before the one that's at `index` there without it.
    pub fn group_moved(&self, group: usize, side: Side, index: usize) -> Self {
        let (mut groups, mut counts) = (self.groups(), self.counts());
        let Some(from) = self.sides().iter().position(|side| side.contains(&group)) else {
            return self.clone();
        };
        let items = groups.remove(group);
        counts[from] -= 1;
        let side = side as usize;
        let start: usize = counts[..side].iter().sum();
        groups.insert(start + index.min(counts[side]), items);
        counts[side] += 1;
        Self::of(groups, counts)
    }

    /// With the group of a section one place further on, or back, which can be the next side.
    pub fn group_nudged(&self, item: Item, on: bool) -> Self {
        let Some((group, _)) = find(&self.groups(), item) else {
            return self.clone();
        };
        let sides = self.sides();
        let at = sides.iter().position(|side| side.contains(&group));
        let side = at.unwrap_or(1);
        let index = group - sides[side].start;
        match on {
            true if group + 1 < sides[side].end => {
                self.group_moved(group, Side::ALL[side], index + 1)
            }
            true if side < 2 => self.group_moved(group, Side::ALL[side + 1], 0),
            false if index > 0 => self.group_moved(group, Side::ALL[side], index - 1),
            false if side > 0 => self.group_moved(group, Side::ALL[side - 1], usize::MAX),
            _ => self.clone(),
        }
    }

    /// Leaves out empty groups, which files from before can have. Says so if there's none at all.
    pub fn repair(&mut self) -> Option<String> {
        let none = self.total() == 0;
        if none {
            self.middle = Part(vec![Vec::new()]);
        }
        let groups = self.groups();
        if groups.iter().any(Vec::is_empty) {
            *self = Self::of(groups, self.counts());
        }
        none.then(|| "there has to be a group".into())
    }
}

/// The group a section is in, and its place there.
fn find(groups: &[Vec<Item>], item: Item) -> Option<(usize, usize)> {
    let mut all = groups.iter().enumerate();
    all.find_map(|(group, items)| {
        let index = items.iter().position(|other| *other == item)?;
        Some((group, index))
    })
}

#[cfg(test)]
mod tests {
    use crate::settings::test_items::{battery, clock, cpu, disk, media, memory, workspaces};
    fn network() -> crate::settings::Item {
        crate::settings::Item::named("network").expect("it's built in")
    }

    fn volume() -> crate::settings::Item {
        crate::settings::Item::named("volume").expect("it's built in")
    }

    use super::*;
    use crate::settings::Settings;

    fn read(text: Value) -> (Arrangement, Vec<String>) {
        let (settings, ignored) = Settings::read(&text.to_string());
        (settings.arrangement, ignored)
    }

    fn arranged(arrangement: Value) -> Arrangement {
        let (arrangement, ignored) = read(json!({ "arrangement": arrangement }));
        assert!(ignored.is_empty(), "{ignored:?}");
        arrangement
    }

    /// Two on the left, none in the center, two on the right.
    fn two_and_two() -> Arrangement {
        arranged(json!({
            "left": [["workspaces"], ["clock", "media"]],
            "middle": null,
            "right": [["volume", "network"], ["cpu", "memory", "disk", "battery", "weather", "keyboard", "tray", "limits", "hue", "power", "gear"]],
        }))
    }

    fn all_there(arrangement: &Arrangement) -> bool {
        let mut items = arrangement.groups().concat();
        items.sort_by_key(|item| Item::all().iter().position(|one| one == item));
        items == Item::all()
    }

    /// Only the sections a test is about, so that a new one fails none.
    fn only(group: &[Item], these: &[Item]) -> Vec<Item> {
        let known = group.iter().filter(|item| these.contains(item));
        known.copied().collect()
    }

    #[test]
    fn every_section_is_arranged_once() {
        use crate::settings::items::*;
        let given =
            json!({"left": [["cpu", "clock", "cpu"]], "middle": [["clock"]], "right": null});
        let groups = arranged(given).groups();
        // Beside what they're next to at first.
        assert_eq!(groups[0][..3], [workspaces(), cpu(), memory()]);
        assert_eq!(groups[0].len(), Item::all().len());
        // The second clock left nothing in the other group, which goes then.
        assert_eq!(groups.len(), 1);
        let given = json!({"left": [[], ["media"]], "middle": null, "right": [["disk"]]});
        let some = arranged(given);
        assert!(all_there(&some));
        assert_eq!(some.groups()[0], [workspaces(), clock()]);
        let second = [media(), volume(), network(), cpu(), memory()];
        assert_eq!(only(&some.groups()[1], &second), second);
        let weather = Item::named("weather").unwrap();
        let keyboard = Item::named("keyboard").unwrap();
        let power = Item::named("power").unwrap();
        let limits = Item::named("limits").unwrap();
        let tray = Item::named("tray").unwrap();
        let third = [
            disk(),
            battery(),
            weather,
            keyboard,
            tray,
            limits,
            power,
            Gear,
        ];
        assert_eq!(only(&some.groups()[2], &third), third);
        // Of a file from before there was a power button, nothing moves for it, nor for the limits, the tray or home.
        let given = json!({"left": [["keyboard", "disk"]], "middle": [["workspaces", "clock", "media", "volume", "network"]], "right": [["cpu", "memory", "battery", "weather"], []]});
        let old = arranged(given).groups();
        let first = [keyboard, tray, disk()];
        assert_eq!(only(&old[0], &first), first);
        let last = [cpu(), memory(), battery(), weather, limits, power, Gear];
        assert_eq!(only(&old[2], &last), last);
        assert_eq!(old.len(), 3);
        let given = json!({"left": [["power", "keyboard"]], "middle": null, "right": [["clock"]]});
        let there = arranged(given).groups();
        assert_eq!(only(&there[0], &[limits, power]), [limits, power]);
    }

    #[test]
    fn a_file_says_none_one_or_several() {
        for (given, counts) in [
            (json!({"left": [["cpu"]]}), [1, 3, 0]),
            // Empty ones are of a file from before, and the sides stay.
            (json!({"left": null, "right": [[]]}), [0, 3, 0]),
            (
                json!({"left": [["clock"], [], ["cpu"], []], "middle": [[]], "right": [[], ["disk"]]}),
                [2, 0, 1],
            ),
            (json!({"left": [[]], "middle": null}), [1, 0, 0]),
            // Not from before, as another part shows.
            (
                json!({"left": ["cpu"], "middle": [["disk"]], "right": []}),
                [1, 1, 0],
            ),
        ] {
            let arrangement = arranged(given);
            assert_eq!(arrangement.counts(), counts);
            assert_eq!(arranged(json!(arrangement)), arrangement);
        }
        assert_eq!(json!(two_and_two())["middle"], Value::Null);
        for wrong in [json!("cpu"), json!([["cpu"], "disk"]), json!([["What?"]])] {
            let (arrangement, ignored) =
                read(json!({"arrangement": {"left": wrong, "right": null}}));
            assert_eq!((arrangement, ignored.len()), (Arrangement::default(), 1));
        }
    }

    /// A widget that was taken away, or whose folder is gone: everything about it stays for when it's back.
    #[test]
    fn what_is_gone_keeps_its_place_and_the_rest_stays() {
        let given = json!({
            "arrangement": {"left": [["workspaces", "cpu", "nowhere-one"]], "middle": [["clock"]], "right": [["nowhere-two"], ["disk"]]},
            "bar": {"pinToCenter": "nowhere-one", "primaryMonitorOnly": ["nowhere-one", "cpu"]},
            "sections": {"nowhere-one": false, "cpu": false},
            "widgets": {"nowhere-one": {"a": 1}},
            "nowhere-two": {"b": 2},
        });
        let (settings, ignored) = Settings::read(&given.to_string());
        assert_eq!(ignored, Vec::<String>::new());
        let gone = Item::remembered("nowhere-one").unwrap();
        assert!(gone.is_gone() && settings.is_hidden(gone));
        assert!(!settings.in_the_box().contains(&gone) && !Item::all().contains(&gone));
        assert_eq!(settings.arrangement.counts(), [1, 1, 2]);
        let these = [workspaces(), cpu(), gone];
        assert_eq!(only(&settings.arrangement.groups()[0], &these), these);
        assert_eq!(settings.bar.primary_monitor_only, [gone, cpu()]);
        assert!(!settings.sections.of_widget("cpu"));
        // A move on the map writes it all again, with what's gone where it was.
        let moved = settings.arrangement.moved(clock(), 0, 0);
        let text = Settings::edit(&given.to_string(), "arrangement", json!(moved)).unwrap();
        let now: Value = serde_json::from_str(&text).unwrap();
        let first = now["arrangement"]["left"][0].as_array().unwrap();
        let these = ["clock", "workspaces", "cpu", "nowhere-one"].map(|name| json!(name));
        assert_eq!(
            first
                .iter()
                .filter(|name| these.contains(name))
                .collect::<Vec<_>>(),
            these.iter().collect::<Vec<_>>()
        );
        assert_eq!(now["arrangement"]["right"][0][0], "nowhere-two");
        assert_eq!(
            (&now["widgets"], &now["nowhere-two"], &now["sections"]),
            (&given["widgets"], &given["nowhere-two"], &given["sections"])
        );
        // What can't be anyone's name is still said, as is a setting nobody ever had.
        assert_eq!(
            Settings::read(r#"{"sections":{"cpuu":3},"what":{}}"#)
                .1
                .len(),
            2
        );
    }

    #[test]
    fn the_home_button_leaves_old_files_without_a_word() {
        let given = json!({
            "sections": {"home": "auto", "cpu": false},
            "arrangement": {"left": [["home"]], "middle": [["clock", "home"], ["cpu"]], "right": null},
            "bar": {"pinToCenter": "home", "primaryMonitorOnly": ["home", "cpu"]},
            "keys": {"openHome": "Ctrl+Alt+H"},
        });
        let (settings, ignored) = Settings::read(&given.to_string());
        assert_eq!(ignored, Vec::<String>::new());
        assert_eq!(settings.arrangement.counts()[0], 0);
        assert_eq!(settings.bar.primary_monitor_only, [cpu()]);
        assert!(settings.pinned().is_none());
        use crate::keys::Shortcut;
        let key = |settings: &Settings| {
            settings
                .keys
                .of(Shortcut::OpenCalendar)
                .map(|key| key.to_string())
        };
        assert_eq!(key(&settings).as_deref(), Some("Ctrl+Alt+H"));
        // Someone's key for the calendar goes first.
        let both = json!({"keys": {"openHome": "Ctrl+Alt+H", "openCalendar": "Ctrl+Alt+C"}});
        assert_eq!(
            key(&Settings::read(&both.to_string()).0).as_deref(),
            Some("Ctrl+Alt+C")
        );
        // It leaves the file with the next change.
        let text = Settings::edit(&given.to_string(), "skin", json!("glass")).unwrap();
        assert!(!text.to_lowercase().contains("home"), "{text}");
    }

    #[test]
    fn a_file_from_before_looks_the_same() {
        let bar = |placement: &str, position: &str| json!({"groupPlacement": placement, "islandsPosition": position});
        // What was set there, which groups that is now.
        for (bar, counts) in [
            (json!({}), [0, 3, 0]),
            (json!({"islandsPosition": "center"}), [0, 3, 0]),
            (json!({"islandsPosition": "left"}), [3, 0, 0]),
            (json!({"islandsPosition": "right"}), [0, 0, 3]),
            (json!({"groupPlacement": "spread"}), [1, 1, 1]),
            (bar("spread", "left"), [1, 1, 1]),
            (bar("islands", "left"), [3, 0, 0]),
        ] {
            let (first, ignored) = read(json!({ "bar": bar }));
            assert_eq!((first.counts(), ignored.len()), (counts, 0), "{bar}");
            assert_eq!(first.groups(), three());
            let given = json!({"left": ["cpu", "clock"], "middle": [], "right": ["workspaces"]});
            let (own, ignored) = read(json!({"bar": bar, "arrangement": given}));
            assert_eq!((own.counts(), ignored.len()), (counts, 0), "{bar}");
            assert_eq!(own.groups()[..2], [vec![cpu(), clock()], vec![media()]]);
            assert_eq!(own.groups()[2][..3], [workspaces(), volume(), network()]);
            assert!(all_there(&own));
        }
        // Mistakes are still said, and only a part with one starts over.
        let given = json!({"left": ["What?"], "middle": ["cpu"]});
        let bar = json!({"groupPlacement": "nowhere"});
        let (own, ignored) = read(json!({"bar": bar, "arrangement": given}));
        assert_eq!((own.counts(), ignored.len()), ([0, 3, 0], 2), "{ignored:?}");
        assert_eq!(own.groups()[0], [workspaces()]);
        // The new way of saying it goes before the old one.
        let given = json!({"middle": [["cpu"]]});
        let bar = json!({"groupPlacement": "spread"});
        let (own, ignored) = read(json!({"bar": bar, "arrangement": given}));
        assert_eq!((own.counts(), ignored.len()), ([0, 1, 0], 1));
    }

    #[test]
    fn an_edit_brings_a_file_from_before_up_to_date() {
        let old = json!({
            "skin": "glass",
            "bar": {"groupPlacement": "spread", "height": 30, "what": 1},
            "arrangement": {"middle": ["cpu"]},
        });
        let edit = |path, value| {
            let text = Settings::edit(&old.to_string(), path, value).unwrap();
            serde_json::from_str::<Value>(&text).unwrap()
        };
        // Not for anything else, so that an older version still reads it.
        assert_eq!(edit("bar.height", json!(30)), old);
        let now = edit("arrangement.left", json!(null));
        assert_eq!(now["bar"], json!({"height": 30, "what": 1}));
        assert_eq!(now["skin"], "glass");
        assert_eq!(read(now.clone()).0.counts(), [0, 1, 1]);
        assert_eq!(
            now["arrangement"]["middle"],
            json!([["cpu", "clock", "media"]])
        );
        // What's set can't be taken for something from before, whatever way it's written.
        let set = |path: &str, value| {
            let text = Settings::edit("", path, value).unwrap();
            read(serde_json::from_str(&text).unwrap()).0.counts()
        };
        assert_eq!(set("arrangement.left", json!(["cpu"])), [1, 3, 0]);
        assert_eq!(set("arrangement.right", json!([])), [0, 3, 0]);
        assert!(Settings::edit("", "arrangement.middle", json!([])).is_err());
        let all = json!({"left": ["cpu"], "middle": [], "right": ["disk"]});
        assert_eq!(set("arrangement", all), [1, 0, 1]);
        for gone in ["bar.groupPlacement", "bar.islandsPosition"] {
            for value in ["left", "spread"] {
                assert!(Settings::edit("", gone, json!(value)).is_err());
            }
        }
    }

    #[test]
    fn there_is_a_group_and_no_more_than_there_can_be() {
        let read = |arrangement| read(json!({ "arrangement": arrangement }));
        let (one, ignored) = read(json!({"left": null, "middle": null, "right": null}));
        assert_eq!((one.counts(), ignored.len()), ([0, 1, 0], 1));
        assert!(all_there(&one));
        let given = vec![json!(["cpu"]); 30];
        let (one, ignored) = read(json!({"left": null, "middle": given, "right": null}));
        assert_eq!((one.counts(), ignored.len()), ([0, 1, 0], 0));
        assert!(all_there(&one));
        let single: Vec<_> = Item::all().iter().map(|item| json!([item])).collect();
        for part in ["left", "middle", "right"] {
            let mut given = json!({"left": null, "middle": null, "right": null});
            given[part] = json!(single);
            assert_eq!(arranged(given).groups().len(), most_groups());
        }
        // Someone who sets it is told instead.
        let set = |value| Settings::edit("", "arrangement", value);
        assert!(set(json!({"left": null, "middle": null, "right": null})).is_err());
        assert!(set(json!(two_and_two())).is_ok());
    }

    #[test]
    fn sections_move_to_where_they_are_dropped() {
        let start = Arrangement::default();
        let group = |arrangement: Arrangement, at: usize| arrangement.groups()[at].clone();
        assert_eq!(group(start.moved(clock(), 1, 2), 1), [media(), clock()]);
        assert_eq!(start.moved(clock(), 1, 0), start);
        assert_eq!(start.moved(clock(), 1, 1), start);
        assert_eq!(
            group(start.moved(media(), 0, 0), 0),
            [media(), workspaces()]
        );
        assert_eq!(group(start.moved(cpu(), 0, 99), 0), [workspaces(), cpu()]);
        // The last one takes its group along.
        assert_eq!(start.moved(workspaces(), 1, 0).counts(), [0, 2, 0]);
        // There and back through every place, whatever groups there are.
        for start in [start, two_and_two()] {
            let mut there = start.with_everywhere(cpu()).swap_remove(0);
            assert_eq!(there.left.0[0], [cpu()]);
            let others = there.groups()[1..].concat();
            let mut seen = vec![there.clone()];
            while there != there.nudged(cpu(), true) {
                there = there.nudged(cpu(), true);
                assert!(all_there(&there) && !there.groups().contains(&Vec::new()));
                let mut now = there.groups().concat();
                now.retain(|item| *item != cpu());
                assert_eq!(now, others);
                seen.push(there.clone());
            }
            // In each group before each of the others and at its end, and in one of its own around all of them.
            assert_eq!(
                seen.len(),
                others.len() + start.groups().len() + start.groups().len() + 3
            );
            assert_eq!(there.right.0.last().unwrap(), &[cpu()]);
            for before in seen.iter().rev().skip(1) {
                there = there.nudged(cpu(), false);
                assert_eq!(there, *before);
            }
        }
    }

    #[test]
    fn past_the_end_of_a_group_is_one_of_its_own() {
        use crate::settings::items::*;
        let start = Arrangement::default();
        let own = start.nudged(media(), true);
        assert_eq!(own.counts(), [0, 4, 0]);
        assert_eq!(own.groups()[1..3], [vec![clock()], vec![media()]]);
        let next = own.nudged(media(), true);
        assert_eq!(next.groups()[1..3][0], [clock()]);
        assert_eq!(next.groups()[2][..2], [media(), volume()]);
        // And over to the next side.
        let right = start.nudged(Gear, true).nudged(Gear, true);
        assert_eq!(
            (right.counts(), &right.right.0[0][..]),
            ([0, 3, 1], &[Gear][..])
        );
    }

    #[test]
    fn groups_move_between_the_sides() {
        // What was a choice of its own is two moves.
        let start = Arrangement::default();
        let spread = start.group_moved(0, Side::Left, 0);
        let spread = spread.group_moved(2, Side::Right, 0);
        assert_eq!(
            (spread.counts(), spread.groups()),
            ([1, 1, 1], start.groups())
        );
        let by_key = start.group_nudged(workspaces(), false);
        assert_eq!(by_key.group_nudged(cpu(), true), spread);
        // Within a side they change places.
        let turned = start.group_moved(0, Side::Center, 1);
        assert_eq!(
            turned.groups()[..2],
            [vec![clock(), media()], vec![workspaces()]]
        );
        // One place at a time from end to end, and back the same way.
        for start in [two_and_two(), Arrangement::default()] {
            let mut there = start.group_nudged(workspaces(), false);
            assert_eq!(there.at(Side::Left).start, 0);
            while there != there.group_nudged(workspaces(), false) {
                there = there.group_nudged(workspaces(), false);
            }
            let mut seen = vec![there.clone()];
            while there != there.group_nudged(workspaces(), true) {
                there = there.group_nudged(workspaces(), true);
                assert!(all_there(&there) && there.total() == start.total());
                seen.push(there.clone());
            }
            assert_eq!(there.right.0.last().unwrap(), &[workspaces()]);
            // Past each of the others, and over both borders.
            assert_eq!(seen.len(), start.total() - 1 + 3);
            for before in seen.iter().rev().skip(1) {
                there = there.group_nudged(workspaces(), false);
                assert_eq!(there, *before);
            }
        }
    }

    #[test]
    fn the_middle_one_is_of_the_center_if_there_is_any() {
        let start = Arrangement::default();
        assert_eq!(start.middle(), 1);
        assert_eq!(start.group_moved(0, Side::Left, 0).middle(), 1);
        assert_eq!(two_and_two().middle(), 1);
        let left = start.group_moved(0, Side::Left, 0);
        let left = left
            .group_moved(1, Side::Left, 1)
            .group_moved(2, Side::Left, 2);
        assert_eq!((left.counts(), left.middle()), ([3, 0, 0], 1));
    }
}
