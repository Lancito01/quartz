//! What the settings window says about how things are: settings that do nothing now, and parts that aren't on the bar.

use super::*;
use crate::panel::Hint;

impl App {
    pub(super) fn hints(&self) -> Vec<Hint> {
        let mut hints = self.windows_hints();
        hints.extend(self.sizes_hint());
        let off = quartz_core::form::off(&self.settings);
        hints.extend(off.into_iter().map(|(path, text)| Hint {
            path,
            text: text.into(),
            off: true,
        }));
        hints
    }

    /// GlazeWM has to have an event for one of the settings, which only newer versions do.
    fn sizes_hint(&self) -> Vec<Hint> {
        let (text, off) = match (self.connected, self.sizes) {
            (false, _) => (
                "GlazeWM can't be reached, so it isn't known whether it can do this.\n\
                 It needs the event \"window_resized\". This is looked at again once GlazeWM runs.",
                true,
            ),
            (true, Some(false)) => (
                "Your GlazeWM doesn't have this yet. It needs the event \"window_resized\",\n\
                 from pull request #1485 of glzr-io/glazewm. Without it, a window resized\n\
                 with the mouse or keys is only noticed at the next change of focus.",
                true,
            ),
            (true, Some(true)) => (
                "Your GlazeWM can do this: it has the event \"window_resized\".",
                false,
            ),
            // It answers in a moment.
            (true, None) => return Vec::new(),
        };
        vec![Hint {
            path: "liveWindowSizes",
            text: text.into(),
            off,
        }]
    }

    /// Parts that are on, but aren't on the main monitor's bar now, and why.
    pub(super) fn idle(&self) -> Vec<(Item, String)> {
        let Some(strip) = self.strips.first() else {
            return Vec::new();
        };
        let state = &self.state;
        let why = |item: Item| match item {
            Item::Workspaces if !self.connected => "GlazeWM can't be reached",
            Item::Workspaces if !self.settings.workspaces.show_names => {
                "its numbers and names are off, and nothing else of it has something to show"
            }
            Item::Media if state.playing.is_none() => "no player is open",
            Item::Volume if state.volume.is_none() => "there's nothing to play sound on",
            Item::Battery if state.load.battery.is_none() => "this PC has none",
            Item::Weather if self.whereabouts().is_none() => "no place is set for it",
            Item::Weather if state.weather.is_none() => "it isn't known yet",
            Item::Keyboard if state.keyboard.is_empty() => "there's only one",
            Item::Limits if state.limits.is_empty() => "no program has said anything about them",
            Item::Tray if state.tray.is_none() => "it isn't known yet",
            Item::Tray if state.through => "nothing is pinned, and clicks go through the bar",
            Item::Power | Item::Gear if state.through => "not while clicks go through the bar",
            _ => "there's no room for it now",
        };
        let all = Item::ALL.iter().copied();
        let off = |item: &Item| {
            let there = strip.bar.places().item(*item).is_some();
            // Without GlazeWM only the sign for click-through can be left of them.
            let whole = *item != Item::Workspaces || self.connected;
            !self.settings.is_hidden(*item) && !(there && whole)
        };
        all.filter(off)
            .map(|item| (item, why(item).into()))
            .collect()
    }
}
