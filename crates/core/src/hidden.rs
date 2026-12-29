//! Sections that are turned off. They keep their place in the arrangement, so that they come back where they were.

use crate::settings::{Arrangement, Item, Settings, Show};

/// Whether the tray can be found at all: on the map, in the box, in the settings, by a key and in what an import says. Off, only
/// its place in the arrangement is kept, for should it turn out not to work on a real taskbar.
pub const TRAY_READY: bool = true;

/// Whether nobody should know of this one yet.
pub fn unfinished(item: Item) -> bool {
    item == Item::Tray && !TRAY_READY
}

/// The same for a setting.
pub fn unfinished_setting(path: &str) -> bool {
    let trays = ["sections.tray", "keys.openTray"].contains(&path) || path.starts_with("tray.");
    trays && !TRAY_READY
}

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

pub fn are_joinable(pair: &[Item]) -> bool {
    matches!(
        pair,
        [Item::Clock, Item::Media] | [Item::Media, Item::Clock]
    )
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
    pub fn show_of(&self, item: Item) -> Option<(&'static str, Show)> {
        let all = &self.sections;
        Some(match item {
            Item::Clock => return None,
            Item::Gear => ("sections.gear", all.gear),
            Item::Workspaces => ("sections.workspaces", all.workspaces),
            Item::Media => ("sections.media", all.media),
            Item::Volume => ("sections.volume", all.volume),
            Item::Network => ("sections.network", all.network),
            Item::Cpu => ("sections.cpu", all.cpu),
            Item::Memory => ("sections.memory", all.memory),
            Item::Disk => ("sections.disk", all.disk),
            Item::Battery => ("sections.battery", all.battery),
            Item::Weather => ("sections.weather", all.weather),
            Item::Keyboard => ("sections.keyboard", all.keyboard),
            Item::Tray => ("sections.tray", all.tray),
            Item::Limits => ("sections.limits", all.limits),
            Item::Power => ("sections.power", all.power),
        })
    }

    pub fn is_hidden(&self, item: Item) -> bool {
        let of = self.show_of(item);
        unfinished(item) || of.is_some_and(|(_, show)| show == Show::Never)
    }

    /// What brings a hidden one back.
    pub fn show_again(item: Item) -> Show {
        match item {
            Item::Workspaces | Item::Gear => Show::Always,
            _ => Show::Auto,
        }
    }

    /// Those that are hidden, in the order they're arranged in.
    pub fn hidden(&self) -> Vec<Item> {
        let mut all = self.arrangement.groups().concat();
        all.retain(|item| self.is_hidden(*item));
        all
    }

    /// Whether the clock and the media section are beside each other, so that they can be one piece.
    pub fn can_join(&self) -> bool {
        seen(&self.arrangement, &self.hidden())
            .iter()
            .any(|group| group.windows(2).any(are_joinable))
    }

    /// The two in their order, while they are one piece.
    pub fn joined(&self) -> Option<[Item; 2]> {
        if !self.media.join_clock {
            return None;
        }
        let groups = seen(&self.arrangement, &self.hidden());
        let mut pairs = groups.iter().flat_map(|group| group.windows(2));
        pairs
            .find(|pair| are_joinable(pair))
            .map(|pair| [pair[0], pair[1]])
    }

    /// Those of them that can be shown again.
    pub fn in_the_box(&self) -> Vec<Item> {
        let mut all = self.hidden();
        all.retain(|item| !unfinished(*item));
        all
    }

    /// Which group a section is in and where that is, in words.
    pub fn place_said(&self, item: Item) -> String {
        let sides = seen_sides(&self.arrangement, &self.hidden());
        let names = ["on the left", "in the center", "on the right"];
        for (groups, side) in sides.iter().zip(names) {
            let at = groups.iter().position(|group| group.contains(&item));
            if let Some(at) = at {
                let joined = match (item, self.joined()) {
                    (Item::Clock, Some(_)) => ", joined with the music",
                    (Item::Media, Some(_)) => ", joined with the clock",
                    _ => "",
                };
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
    use super::*;
    use crate::form;

    #[test]
    fn what_is_joined_moves_as_one() {
        use Item::*;
        let mut settings: Settings = serde_json::from_str(
            r#"{"media":{"joinClock":true},"sections":{"disk":false},"arrangement":{"left":null,"middle":[["workspaces","clock","disk","media","volume"]],"right":[["network","cpu","memory","battery","weather"]]}}"#,
        )
        .unwrap();
        assert_eq!(settings.joined(), Some([Clock, Media]));
        let hidden = settings.hidden();
        let shown = |one: &Arrangement| seen(one, &hidden).concat();
        let start = shown(&settings.arrangement);
        // Both ways to every end, by either of them, and never apart.
        for item in [Clock, Media, Volume, Workspaces] {
            for on in [true, false] {
                let mut there = settings.clone();
                for _ in 0..200 {
                    let next = there.nudged(item, on);
                    if next == there.arrangement {
                        break;
                    }
                    there.arrangement = next;
                    assert_eq!(there.joined(), Some([Clock, Media]));
                }
                assert_eq!(there.nudged(item, on), there.arrangement);
                let order = shown(&there.arrangement);
                let end = if on { order.last() } else { order.first() };
                let ends = if [Clock, Media].contains(&item) {
                    vec![Clock, Media]
                } else {
                    vec![item]
                };
                assert!(ends.contains(end.unwrap()), "{order:?}");
                assert_eq!(order.len(), start.len());
            }
        }
        // One step takes them past the whole of the next one.
        settings.arrangement = settings.nudged(Volume, false);
        assert_eq!(
            shown(&settings.arrangement)[..4],
            [Workspaces, Volume, Clock, Media]
        );
        assert!(
            settings
                .place_said(Media)
                .ends_with("joined with the clock")
        );
        settings.media.join_clock = false;
        assert_eq!(settings.joined(), None);
    }

    #[test]
    fn each_is_hidden_by_its_own_setting() {
        for item in Item::ALL.iter().filter(|item| !unfinished(**item)) {
            let Some((path, _)) = Settings::default().show_of(*item) else {
                assert_eq!(*item, Item::Clock);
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
        assert_eq!(settings.hidden()[..2], [Item::Network, Item::Cpu]);
        let hidden = settings.hidden();
        assert!(!settings.in_the_box().iter().any(|item| unfinished(*item)));
        let there = |on| seen(&settings.nudged(Item::Volume, on), &hidden).concat();
        let place = |order: &[Item], item| order.iter().position(|other| *other == item);
        let now = there(true);
        assert_eq!(
            place(&now, Item::Memory).map(|at| at + 1),
            place(&now, Item::Volume)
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
        use Item::*;
        let text = r#"{"sections":{"network":false,"cpu":false},"arrangement":{"left":null,
            "middle":[["workspaces"],["network","cpu"],["clock","media","volume","memory","disk","battery","weather",
            "keyboard","tray","limits","power"]],"right":null}}"#;
        let settings = Settings::read(text).0;
        let hidden = settings.hidden();
        let groups = |to: &Arrangement| seen(to, &hidden);
        assert_eq!(groups(&settings.arrangement).len(), 2);
        // They come back where they were.
        assert_eq!(settings.arrangement.groups()[1], [Network, Cpu]);
        let past = settings.group_nudged(Clock, false);
        assert_eq!(groups(&past)[0][0], Clock);
        assert_eq!(settings.place_said(Clock), "group 2 of 2 in the center");
        assert_eq!(settings.place_said(Cpu), "hidden");
        let joined = settings.nudged(Workspaces, true);
        assert_eq!(groups(&joined)[0][..2], [Workspaces, Clock]);
        assert!(joined.groups().contains(&vec![Network, Cpu]));
    }
}
