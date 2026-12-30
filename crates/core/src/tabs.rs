//! A row of names on the bar of which one is the one that's there, and what can be beside it: a map of windows, signs, words
//! and the icons of windows. Quartz makes it shorter when there's no room.

use crate::{settings::choice, tiling::map::Map, widget::Symbol};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

choice!(
    /// How the row looks.
    Style {
        /// Keys of a keyboard, with a ring around the current one.
        Keys,
        /// In a groove, with a bead under the current one.
        Track,
        /// Dots, of which only the current one has its name.
        #[default] String,
        /// Filled buttons.
        Solid,
    }
);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tabs {
    pub style: Style,
    /// Whether its buttons are narrow. `None` is once there's no room for wide ones.
    pub thin: Option<bool>,
    pub tabs: Vec<Tab>,
    /// Where windows are, right after the tabs. A click on it opens the layouts, the wheel changes to another and the middle
    /// button puts moved windows back, so only a built-in one has it.
    pub map: Option<Map>,
    /// Signs and words after that, in this order.
    pub notes: Vec<Note>,
    /// The icons of these windows come last, which Quartz looks up. A few and a number stand for all when it's tight. Only a
    /// built-in one has any.
    pub windows: Vec<Window>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tab {
    /// What the widget knows it by. It keeps its picture, and glides, as long as that's the same.
    pub key: String,
    pub label: String,
    /// A colour of the theme by its name in the file, like `accent`.
    pub color: Cow<'static, str>,
    pub current: bool,
    /// Half seen, as for one with nothing in it.
    pub dim: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub key: String,
    pub says: Says,
    /// Whether it's there however little room there is, also when all the rest of the section has given way.
    pub stays: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Says {
    /// In a colour of the theme by its name. It can't be clicked.
    Sign(Symbol, Cow<'static, str>),
    /// A word or two, to be clicked.
    Words(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Window {
    pub key: String,
    pub handle: isize,
    pub focused: bool,
}

/// Which of so many show in `slots` places: the first ones, with a place left for how many more there are. The `focused` one
/// is always among them.
pub fn shown(count: usize, focused: Option<usize>, slots: usize) -> Vec<usize> {
    if count <= slots {
        return (0..count).collect();
    }
    let mut shown: Vec<_> = (0..slots.saturating_sub(1)).collect();
    if let Some((last, focused)) = shown.last_mut().zip(focused) {
        *last = focused.max(*last);
    }
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_few_stand_for_many() {
        assert_eq!(shown(4, None, 4), [0, 1, 2, 3]);
        assert_eq!(shown(5, None, 4), [0, 1, 2]);
        assert_eq!(shown(5, Some(1), 4), [0, 1, 2]);
        assert_eq!(shown(9, Some(7), 4), [0, 1, 7]);
        assert_eq!(shown(9, Some(7), 100).len(), 9);
        assert!(shown(0, None, 4).is_empty());
    }
}
