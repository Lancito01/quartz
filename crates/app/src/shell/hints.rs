//! What the settings window says about how things are: settings that do nothing now, and parts that aren't on the bar.

use super::*;
use crate::panel::Hint;
use quartz_core::widget::Face;

impl App {
    pub(super) fn hints(&self) -> Vec<Hint> {
        let mut hints: Vec<Hint> = self.startup_hint().into_iter().collect();
        hints.extend(self.widgets.iter().filter_map(|(item, widget)| {
            let (text, off) = widget.hint()?;
            let path = &*item.widget()?.show_path;
            Some(Hint { path, text, off })
        }));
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
        let (text, off) = match (self.desk.connected, self.sizes) {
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
        // Only a part of it can be left, which isn't what it's for.
        let partial = |item: Item| self.widget(item).is_some_and(|widget| widget.is_partial());
        let why = |item: Item| match item {
            _ if state.through && item.widget().is_some_and(|spec| spec.clicks) => {
                "not while clicks go through the bar"
            }
            _ if item.widget().is_some()
                && (partial(item) || strip.here.face(state, item).is_none()) =>
            {
                self.widget(item)
                    .map_or("it isn't there", |widget| widget.idle())
            }
            _ if state.through
                && state.widgets.iter().any(|one| {
                    one.0 == item && matches!(&one.1, Face::Icons { icons } if icons.is_empty())
                }) =>
            {
                "nothing is pinned, and clicks go through the bar"
            }
            Item::Gear if state.through => "not while clicks go through the bar",
            _ => "there's no room for it now",
        };
        let all = Item::all().iter().copied();
        let off = |item: &Item| {
            let there = strip.bar.places().item(*item).is_some();
            !self.settings.is_hidden(*item) && (!there || partial(*item))
        };
        all.filter(off)
            .map(|item| (item, why(item).into()))
            .collect()
    }
}
