//! Sections that are turned off. They keep their place in the arrangement, so that they come back where they were.

use crate::form::item_name;
use crate::settings::{Arrangement, Item, Settings};

/// The groups of each side with what's on them, without parts that are hidden, and without groups that only have such.
pub fn seen_sides(arrangement: &Arrangement, hidden: &[Item]) -> [Vec<Vec<Item>>; 3] {
    let groups = arrangement.groups();
    arrangement.sides().map(|side| {
        let mut side = groups[side].to_vec();
        side.iter_mut()
            .for_each(|group| group.retain(|item| !hidden.contains(item)));
        side.retain(|group| !group.is_empty());
        side
    })
}

/// The same without the sides.
pub fn seen(arrangement: &Arrangement, hidden: &[Item]) -> Vec<Vec<Item>> {
    seen_sides(arrangement, hidden).concat()
}

/// Two sections beside each other that can be one piece. Only a widget can say so of itself and another section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    /// In their order on the bar.
    pub items: [Item; 2],
    /// The widget that says so, whose setting it is.
    pub by: Item,
    /// Where that is, and whether it's on.
    pub path: &'static str,
    pub on: bool,
}

impl Pair {
    /// What one of them is in a sentence.
    fn name(self, item: Item) -> String {
        let joins = item
            .widget()
            .and_then(|spec| spec.joins)
            .filter(|_| item == self.by);
        joins.map_or_else(
            || item_name(item).to_lowercase(),
            |joins| joins.called.to_owned(),
        )
    }

    /// The one that `item` is beside.
    pub fn other(self, item: Item) -> Item {
        let [first, second] = self.items;
        if item == first { second } else { first }
    }

    /// What can be done with them.
    pub fn offer(self) -> String {
        let (other, by) = (self.name(self.other(self.by)), self.name(self.by));
        format!("Right-click the {other} or the {by} to join them")
    }

    /// The same, about one of them.
    pub fn hint(self, item: Item) -> String {
        let other = self.name(self.other(item));
        match self.on {
            true => format!("Right-click to separate it from the {other}"),
            false => format!("Right-click to join it with the {other}"),
        }
    }
}

/// The widget of these two that can be one piece with the other, and where that's set.
fn joins([first, second]: [Item; 2]) -> Option<(Item, &'static str)> {
    let with = |one: Item, other: Item| {
        let joins = one
            .widget()?
            .joins
            .filter(|joins| joins.with == other.name())?;
        Some((one, joins.path))
    };
    with(first, second).or_else(|| with(second, first))
}

/// The bar with a section in each place it can have. Two that are `joined` go together, and nothing comes between them.
pub fn everywhere(
    arrangement: &Arrangement,
    hidden: &[Item],
    item: Item,
    joined: Option<[Item; 2]>,
) -> Vec<Arrangement> {
    let Some(pair) = joined else {
        return arrangement.with_everywhere(item);
    };
    let arrangement = arrangement.glued(pair);
    if pair.contains(&item) {
        let all = arrangement.with_everywhere(pair[0]).into_iter();
        return all.map(|one| one.glued(pair)).collect();
    }
    let mut all = arrangement.with_everywhere(item);
    all.retain(|one| {
        let groups = seen(one, hidden);
        groups
            .iter()
            .any(|group| group.windows(2).any(|two| two == pair))
    });
    all
}

impl Settings {
    /// Where it's set whether a section shows, and what's set. None for those that always do.
    pub fn show_of(&self, item: Item) -> Option<(&'static str, bool)> {
        let all = &self.sections;
        Some(match item {
            Item::Gear => ("sections.gear", all.gear),
            _ => {
                let spec = item.widget().filter(|spec| !spec.always)?;
                (spec.show_path, all.of_widget(spec.name))
            }
        })
    }

    pub fn is_hidden(&self, item: Item) -> bool {
        let of = self.show_of(item);
        item.is_gone() || of.is_some_and(|(_, on)| !on)
    }

    /// Those that are hidden, in the order they're arranged in.
    pub fn hidden(&self) -> Vec<Item> {
        let mut all = self.arrangement.groups().concat();
        all.retain(|item| self.is_hidden(*item));
        all
    }

    /// These two as a pair, if they can be one piece while they're beside each other.
    pub fn pair(&self, items: [Item; 2]) -> Option<Pair> {
        let (by, path) = joins(items)?;
        let key = path.rsplit('.').next().unwrap_or_default();
        let on = self
            .option_of(by.widget()?, key)
            .is_some_and(|on| *on == true);
        Some(Pair {
            items,
            by,
            path,
            on,
        })
    }

    /// Those that are beside each other, and can be one piece.
    pub fn pairs(&self) -> Vec<Pair> {
        let groups = seen(&self.arrangement, &self.hidden());
        let beside = groups.iter().flat_map(|group| group.windows(2));
        beside
            .filter_map(|pair| self.pair([pair[0], pair[1]]))
            .collect()
    }

    /// The pair that a section is in: the one that is one piece, if it could be in two.
    pub fn pair_of(&self, item: Item) -> Option<Pair> {
        let all = self
            .pairs()
            .into_iter()
            .filter(|pair| pair.items.contains(&item));
        all.max_by_key(|pair| pair.on)
    }

    /// Those that could be one piece, while nothing is.
    pub fn unjoined(&self) -> Option<Pair> {
        let all = self.pairs();
        let none = all.iter().all(|pair| !pair.on);
        all.into_iter().next().filter(|_| none)
    }

    /// The two in their order that are one piece. Only one pair is at a time.
    pub fn joined(&self) -> Option<[Item; 2]> {
        self.pairs()
            .into_iter()
            .find(|pair| pair.on)
            .map(|pair| pair.items)
    }

    /// Those of them that can be shown again.
    pub fn in_the_box(&self) -> Vec<Item> {
        let mut all = self.hidden();
        all.retain(|item| !item.is_gone());
        all
    }

    /// Which group a section is in and where that is, in words.
    pub fn place_said(&self, item: Item) -> String {
        let sides = seen_sides(&self.arrangement, &self.hidden());
        let names = ["on the left", "in the center", "on the right"];
        for (groups, side) in sides.iter().zip(names) {
            let at = groups.iter().position(|group| group.contains(&item));
            if let Some(at) = at {
                let joined = self.pair_of(item).filter(|pair| pair.on);
                let joined =
                    joined.map(|pair| format!(", joined with the {}", pair.name(pair.other(item))));
                let joined = joined.unwrap_or_default();
                return format!("group {} of {} {side}{joined}", at + 1, groups.len());
            }
        }
        "hidden".into()
    }

    /// The arrangement with a section one place further on among those that show, or back.
    pub fn nudged(&self, item: Item, on: bool) -> Arrangement {
        let Some(pair) = self.joined() else {
            return self.until_seen(|to| to.nudged(item, on));
        };
        let hidden = self.hidden();
        let look = |one: &Arrangement| seen_sides(one, &hidden);
        let (now, mut all) = (
            look(&self.arrangement),
            everywhere(&self.arrangement, &hidden, item, Some(pair)),
        );
        if !on {
            all.reverse();
        }
        let mut next = all.into_iter().skip_while(|one| look(one) != now);
        next.find(|one| look(one) != now)
            .unwrap_or_else(|| self.arrangement.clone())
    }

    /// The same with its whole group.
    pub fn group_nudged(&self, item: Item, on: bool) -> Arrangement {
        self.until_seen(|to| to.group_nudged(item, on))
    }

    fn until_seen(&self, next: impl Fn(&Arrangement) -> Arrangement) -> Arrangement {
        let (start, hidden) = (&self.arrangement, self.hidden());
        let mut to = start.clone();
        loop {
            let next = next(&to);
            if next == to {
                return start.clone();
            }
            to = next;
            if seen_sides(&to, &hidden) != seen_sides(start, &hidden) {
                return to;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    fn volume() -> crate::settings::Item {
        crate::settings::Item::named("volume").expect("it's built in")
    }

    use crate::settings::test_items::{clock, cpu, media, memory, workspaces};
    fn network() -> crate::settings::Item {
        crate::settings::Item::named("network").expect("it's built in")
    }

    use super::*;
    use crate::form;

    #[test]
    fn what_is_joined_moves_as_one() {
        let both = [clock(), media()];
        // Read as the program does, which fills in whether each widget shows.
        let mut settings = Settings::read(
            r#"{"media":{"joinClock":true},"sections":{"disk":false},"arrangement":{"left":null,"middle":[["workspaces","clock","disk","media","volume"]],"right":[["network","cpu","memory","battery","weather"]]}}"#,
        )
        .0;
        assert_eq!(settings.joined(), Some(both));
        let hidden = settings.hidden();
        let shown = |one: &Arrangement| seen(one, &hidden).concat();
        let start = shown(&settings.arrangement);
        // Both ways to every end, by either of them, and never apart.
        for item in [clock(), media(), volume(), workspaces()] {
            for on in [true, false] {
                let mut there = settings.clone();
                for _ in 0..200 {
                    let next = there.nudged(item, on);
                    if next == there.arrangement {
                        break;
                    }
                    there.arrangement = next;
                    assert_eq!(there.joined(), Some(both));
                }
                assert_eq!(there.nudged(item, on), there.arrangement);
                let order = shown(&there.arrangement);
                let end = if on { order.last() } else { order.first() };
                let ends = if both.contains(&item) {
                    both.to_vec()
                } else {
                    vec![item]
                };
                assert!(ends.contains(end.unwrap()), "{order:?}");
                assert_eq!(order.len(), start.len());
            }
        }
        // One step takes them past the whole of the next one.
        settings.arrangement = settings.nudged(volume(), false);
        assert_eq!(
            shown(&settings.arrangement)[..4],
            [workspaces(), volume(), clock(), media()]
        );
        assert!(
            settings
                .place_said(media())
                .ends_with("joined with the clock")
        );
        assert!(
            settings
                .place_said(clock())
                .ends_with("joined with the music")
        );
        let apart = Settings {
            arrangement: settings.arrangement.clone(),
            ..Settings::default()
        };
        assert_eq!(apart.joined(), None);
        let pair = apart.pair_of(clock()).unwrap();
        assert_eq!(
            (pair.by, pair.path, pair.on),
            (media(), "media.joinClock", false)
        );
        assert_eq!(
            pair.offer(),
            "Right-click the clock or the music to join them"
        );
        assert_eq!(pair.hint(media()), "Right-click to join it with the clock");
    }

    #[test]
    fn each_is_hidden_by_its_own_setting() {
        for item in Item::all() {
            let Some((path, _)) = Settings::default().show_of(*item) else {
                assert_eq!(*item, clock());
                continue;
            };
            let text = Settings::edit("", path, false.into()).unwrap();
            let settings = Settings::read(&text).0;
            assert!(settings.is_hidden(*item) && settings.hidden().contains(item));
            assert_eq!(form::value(&settings, path), false);
            let text = Settings::edit(&text, path, "auto".into()).unwrap();
            assert!(!Settings::read(&text).0.is_hidden(*item));
        }
    }

    #[test]
    fn keys_step_over_what_is_hidden() {
        let text = r#"{"sections":{"network":false,"cpu":false,"memory":true},
            "arrangement":{"left":null,"middle":[["volume","network","cpu","memory"],["clock"]],"right":null}}"#;
        let settings = Settings::read(text).0;
        assert_eq!(settings.hidden()[..2], [network(), cpu()]);
        let hidden = settings.hidden();
        let there = |on| seen(&settings.nudged(volume(), on), &hidden).concat();
        let place = |order: &[Item], item| order.iter().position(|other| *other == item);
        let now = there(true);
        assert_eq!(
            place(&now, memory()).map(|at| at + 1),
            place(&now, volume())
        );
        // The first of all gets a group of its own, there and then at the left, and stays.
        let first = seen(&settings.arrangement, &hidden)[0][0];
        let mut there = settings.clone();
        for _ in 0..5 {
            there.arrangement = there.nudged(first, false);
        }
        assert_eq!(seen_sides(&there.arrangement, &hidden)[0], [[first]]);
        assert_eq!(there.nudged(first, false), there.arrangement);
    }
    #[test]
    fn a_group_with_only_hidden_ones_is_stepped_over() {
        let text = r#"{"sections":{"network":false,"cpu":false},"arrangement":{"left":null,
            "middle":[["workspaces"],["network","cpu"],["clock","media","volume","memory","disk","battery","weather",
            "keyboard","tray","limits","power"]],"right":null}}"#;
        let settings = Settings::read(text).0;
        let hidden = settings.hidden();
        let groups = |to: &Arrangement| seen(to, &hidden);
        assert_eq!(groups(&settings.arrangement).len(), 2);
        // They come back where they were.
        assert_eq!(settings.arrangement.groups()[1], [network(), cpu()]);
        let past = settings.group_nudged(clock(), false);
        assert_eq!(groups(&past)[0][0], clock());
        assert_eq!(settings.place_said(clock()), "group 2 of 2 in the center");
        assert_eq!(settings.place_said(cpu()), "hidden");
        let joined = settings.nudged(workspaces(), true);
        assert_eq!(groups(&joined)[0][..2], [workspaces(), clock()]);
        assert!(joined.groups().contains(&vec![network(), cpu()]));
    }
}
