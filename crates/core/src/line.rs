//! A few words on the bar with more of them while there's room, dots to set them apart, signs that are seen over anything, and a
//! pill for what runs. Quartz makes it shorter when there's no room.

use crate::{settings::choice, widget::Symbol};
use serde::{Deserialize, Serialize};

choice!(
    /// When it has all of its words.
    Keeps {
        /// While nothing else needs the room.
        #[default] Auto,
        /// As long as there's any.
        Preferred,
        Always,
        Never,
    }
);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    /// What's always said, and that with the rest.
    pub short: String,
    pub long: String,
    pub keeps: Keeps,
    /// Whether there's a dot before it, and after it.
    pub dots: [bool; 2],
    /// On a ground of their own. They stay however little room there is, so only a built-in one has any.
    pub signs: Vec<Symbol>,
    pub pill: Option<Pill>,
}

/// What runs, or is about to start. It goes when it's tight.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pill {
    /// What the widget knows it by. It stays the same one, and only counts, as long as that's the same.
    pub key: String,
    pub symbol: Symbol,
    pub title: String,
    /// What's left, if it's anything, and the widest that gets while this runs.
    pub left: Option<String>,
    pub widest: String,
    /// How much of it is over, from 0 to 1.
    pub share: f32,
    /// Neither running nor over.
    pub paused: bool,
    /// It ended and nobody has seen that, so it stands out.
    pub lit: bool,
}

impl Line {
    pub fn text(&self, long: bool) -> &str {
        if long { &self.long } else { &self.short }
    }

    /// Whether another is the same but for the numbers of its pill, which have their room: nothing moves for that.
    pub fn only_counts(&self, other: &Self) -> bool {
        let still = |line: &Self| {
            let pill = line.pill.clone().map(|pill| Pill {
                left: pill.left.map(|_| String::new()),
                share: 0.0,
                ..pill
            });
            Self {
                pill,
                ..line.clone()
            }
        };
        still(self) == still(other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_alone_move_nothing() {
        let pill = Pill {
            key: "a".into(),
            symbol: Symbol::Pause,
            title: "Tea".into(),
            left: Some("1:00".into()),
            widest: "0:00".into(),
            share: 0.1,
            paused: false,
            lit: false,
        };
        let line = |pill| Line {
            short: "9:41".into(),
            pill: Some(pill),
            ..Line::default()
        };
        let now = line(pill.clone());
        assert!(now.only_counts(&line(Pill {
            left: Some("0:59".into()),
            share: 0.2,
            ..pill.clone()
        })));
        assert!(!now.only_counts(&line(Pill {
            left: None,
            ..pill.clone()
        })));
        assert!(!now.only_counts(&line(Pill { lit: true, ..pill })));
        assert!(!now.only_counts(&Line {
            short: "9:42".into(),
            ..now.clone()
        }));
    }
}
