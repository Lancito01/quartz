//! What's playing, as a widget has the bar show it: the cover behind, bars that move, the controls, and the title or how far it
//! is. Quartz goes on with the time by itself.

use crate::{players::Timeline, settings::choice};
use serde::{Deserialize, Serialize};

choice!(
    /// How the controls look.
    Style {
        /// In a pill, with the progress around play.
        Pill,
        /// Only play, until the pointer is there.
        Tucked,
        /// All of it in a capsule that fills up as the track plays.
        Capsule,
        /// Only the title, until the pointer is there.
        #[default] Modern,
        /// None at all: they're on the flyout.
        Off,
    }
);
choice!(
    /// Where the cover shows in full, fading out from there.
    Cover { Off, Left, #[default] Right, Center, Full }
);

/// What the bars go by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Bars {
    /// They move by themselves while it plays.
    Dance,
    /// The heights the widget sends, which only a built-in one can.
    Follow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Control {
    Previous,
    /// Or pause.
    Play,
    Next,
}

impl Control {
    /// From the left.
    pub const ALL: [Self; 3] = [Self::Previous, Self::Play, Self::Next];
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    /// Whose it is. The cover of another one starts straight.
    pub of: String,
    pub title: String,
    pub playing: bool,
    /// None for what has no end.
    pub line: Option<Timeline>,
    pub style: Style,
    /// What the picture behind it is known by. Pictures come from `Widget::pictures`, so only a built-in one has any.
    pub picture: Option<String>,
    pub cover: Cover,
    /// Whether the cover turns while it plays.
    pub spins: bool,
    /// The program whose icon is before the title, by the name Windows has for it. Only for a built-in one too.
    pub program: Option<String>,
    pub bars: Option<Bars>,
}

impl Track {
    /// What it's built by: its style, and whether it has bars and an icon. With others it's made anew.
    pub fn build(&self) -> (Style, bool, bool) {
        (self.style, self.bars.is_some(), self.program.is_some())
    }

    /// Whether there's a picture to be seen behind it.
    pub fn is_covered(&self) -> bool {
        self.picture.is_some() && self.cover != Cover::Off
    }
}
