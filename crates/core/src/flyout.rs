//! What pops up beside the bar when one of its sections is clicked: where it goes, what's on it, and how the keyboard gets
//! around in it. What's on it is a list of parts that say everything about themselves, so drawing them, clicking them and
//! reading them out all work the same for every flyout.

use crate::{
    color::Rgb,
    panel::Rect,
    presets::Theme,
    settings::{Edge, Item},
    tiling::Layout,
    widget::Symbol,
};

pub use crate::disc::{Disc, Spot};

/// The sections that have one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// One of a widget's.
    Widget(Item),
    /// The layout of the workspace, opened from its map.
    Tiling,
    /// Widgets that wait for a yes or a no. It opens by itself, from the warning sign.
    Approval,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Approval => "Widgets waiting",
            Self::Widget(item) => item
                .widget()
                .and_then(|spec| spec.flyout)
                .unwrap_or(item.name()),
            Self::Tiling => "Layouts",
        }
    }

    /// Whether it leaves the focus where it is, unless someone types there or a key opened it.
    pub fn leaves_focus(self) -> bool {
        match self {
            Self::Widget(item) => item.widget().is_some_and(|spec| spec.leaves_focus),
            Self::Approval => true,
            Self::Tiling => false,
        }
    }
}

/// A colour of the theme, by what it's for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Ink {
    Text,
    Quiet,
    Accent,
    /// What's beside the accent in a graph of two things.
    Second,
    /// Where a wave of the volume starts and ends.
    Start,
    End,
    /// Something's off that's usually on, or a day of the weekend.
    Alert,
    /// The theme's colour for what's about the sky.
    Sky,
}

/// How much of the colour behind the parts of a flyout is a well's, over glass.
pub const WELL: f32 = 0.06;

/// What's asked of a text by the WCAG.
const ENOUGH: f32 = 4.5;

/// How much of the accent is in the ground of what's chosen: as much as leaves `Ink::Text` readable. Quiet texts aren't for
/// there.
pub fn lit(theme: &Theme, grounds: &[Rgb]) -> f32 {
    const MOST: u8 = 32;
    let reads = |share: &f32| {
        let mut lit = grounds
            .iter()
            .map(|ground| ground.mix(theme.accent, *share));
        lit.all(|ground| theme.text.contrast(ground) >= ENOUGH)
    };
    let shares = (0..=MOST).rev().map(|share| f32::from(share) / 100.0);
    shares.into_iter().find(reads).unwrap_or(0.0)
}

/// What shows on all of these, however strong they are: a colour of the theme if there is one. A `text` takes more contrast
/// than a sign.
pub fn over(theme: &Theme, grounds: &[Rgb], text: bool) -> Rgb {
    let enough = if text { ENOUGH } else { 3.0 };
    let least = |rgb: &Rgb| {
        let all = grounds.iter().map(|ground| rgb.contrast(*ground));
        all.fold(f32::INFINITY, f32::min)
    };
    let all = [theme.bg, theme.text, Rgb(0xffffff), Rgb(0)];
    let best = || all.into_iter().max_by(|a, b| least(a).total_cmp(&least(b)));
    let shows = all.into_iter().find(|rgb| least(rgb) >= enough);
    shows.or_else(best).unwrap_or(theme.text)
}

/// All that a text can be on, at the worst: beside a well or in one. `tint` is that of glass, over whatever is behind it.
pub fn grounds(theme: &Theme, tint: Option<f32>) -> Vec<Rgb> {
    let Some(tint) = tint else {
        return vec![theme.bg, theme.surface()];
    };
    let behind = |rgb| theme.bg.mix(Rgb(rgb), 1.0 - tint);
    let bare = [behind(0), behind(0xffffff), theme.surface()];
    let wells = bare.map(|ground| ground.mix(theme.text, WELL));
    [bare, wells].concat()
}

/// As much of a colour as can be read on all of these, and of the text's for the rest.
fn readable(rgb: Rgb, theme: &Theme, grounds: &[Rgb]) -> Rgb {
    const STEPS: u8 = 20;
    let mixed = |step| rgb.mix(theme.text, f32::from(step) / f32::from(STEPS));
    let reads = |rgb: &Rgb| grounds.iter().all(|ground| rgb.contrast(*ground) >= ENOUGH);
    (0..=STEPS).map(mixed).find(reads).unwrap_or(theme.text)
}

impl Ink {
    /// For a text on one of these. Many themes have an accent that's too faint for that.
    pub fn on(self, theme: &Theme, grounds: &[Rgb]) -> Rgb {
        readable(self.of(theme), theme, grounds)
    }

    /// For anything that isn't a text.
    pub fn of(self, theme: &Theme) -> Rgb {
        match self {
            Self::Text => theme.text,
            Self::Quiet => theme.bg.mix(theme.text, 0.72),
            Self::Accent => theme.accent,
            Self::Second => theme.memory,
            Self::Start => theme.volume_start,
            Self::End => theme.volume_end,
            Self::Alert => theme.icon,
            Self::Sky => theme.weather,
        }
    }
}

/// Small pictures, drawn by whoever shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Sign {
    /// With this many waves, up to 2.
    Speaker(u8),
    SpeakerOff,
    Mic,
    MicOff,
    /// Things that make or take sound.
    Speakers,
    Headphones,
    Screen,
    Plug,
    Note,
    Previous,
    Play,
    Pause,
    Next,
    /// To what's before, and after, this.
    Earlier,
    Later,
    /// No network.
    Offline,
    /// What can be done with the PC. The last is also for all of it.
    Lock,
    Moon,
    Leave,
    Restart,
    Power,
    /// What's left of something.
    Gauge,
    /// What's still to do, and what's done.
    Open,
    Done,
    Add,
    Close,
    /// The icon of a widget.
    Own(Item),
    /// To the next one, and to the end of it all.
    Skip,
    Stop,
    /// Shows more, or less if it's `true`.
    Fold(bool),
}

/// How wide the picture of an icon is, by the font size.
pub const PICTURE: f32 = 1.25;

/// What a sign stands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Plate {
    /// Nothing, until the pointer is there.
    Bare,
    Soft,
    /// The accent, for what's chosen or on.
    Accent,
    /// The colour of the text, for the one thing that's used most.
    Solid,
    /// As `Ink::Alert`.
    Alert,
}

/// One line of a graph, as points from 0 to 1 across and up.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Line {
    pub points: Vec<(f32, f32)>,
    pub ink: Ink,
}

/// How a part looks. Lengths are in pixels at 100% scaling.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Look {
    /// The ground of one thing, with some of the accent if it's `lit`.
    Tile {
        lit: bool,
    },
    /// The same with a cover behind it, blurred and fading out, or only a `hint` of its colours. Pictures are known by a name.
    Backdrop {
        key: String,
        hint: bool,
    },
    /// Bold digits that each roll to the next one when they change, as on a slot machine. From the left.
    Number {
        text: String,
        size: f32,
        ink: Ink,
    },
    /// Fills its place, with round corners.
    Picture {
        key: String,
    },
    /// The icon of an app, or a note without one, on a ground of its own if it's not `small`.
    Badge {
        icon: Option<String>,
        small: bool,
    },
    /// The icon of a program, or a window without one, in the middle of its place. It lights up under the pointer, and
    /// with `Act::Widget` it's clicked like the program's own, and dragged.
    Icon {
        key: Option<String>,
    },
    /// A sign in a circle.
    Round {
        sign: Sign,
        plate: Plate,
    },
    /// A line that marks one of several.
    Strip,
    /// A disc in the colour of an event, with a ring around it if it's the one that's `chosen`.
    Dot {
        color: u8,
        chosen: bool,
    },
    /// A word on a disc of the accent, in the middle of it: today.
    Mark {
        text: String,
        size: f32,
    },
    /// Only shows under the pointer, as light on all of `lights`, which starts from the part's own corner.
    Press {
        lights: Rect,
        radius: f32,
    },
    /// In bold, and going back and forth if it's too long.
    Title {
        text: String,
        size: f32,
    },
    /// In the middle of its place from top to bottom, from its left, or ending at its right for an `align` of 1.
    Text {
        text: String,
        size: f32,
        bold: bool,
        ink: Ink,
        align: f32,
    },
    /// A pill with a sign and a word. One that's `lit` stands out in that colour.
    Button {
        sign: Option<Sign>,
        label: String,
        lit: Option<Ink>,
    },
    /// Three kinds of sliders. The first is a thick one that's filled up to the value, and shows it while someone's on it if
    /// it's `numbered`. The second is a row of beads that swell around the value, and the last a thin line. The first two are
    /// grey while what they set is `off`.
    Bar {
        off: bool,
        numbered: bool,
    },
    Wave {
        off: bool,
    },
    Line,
    /// A thick line through these colours, with a knob on it.
    Track {
        stops: Vec<Rgb>,
    },
    /// A round field to point at, which fills its place.
    Disc(Disc),
    /// A disc of any colour, with a ring around it if it's the one that's `chosen`.
    Swatch {
        rgb: Rgb,
        chosen: bool,
    },
    /// A line too, which waves behind the value and flows back from it while it's `moving`.
    Flow {
        moving: bool,
    },
    /// How full something is, from 0 to 1.
    Meter {
        share: f32,
        ink: Ink,
    },
    /// Lines with what's under them filled. If it's `mirrored`, there are two, and the second goes down from the middle.
    Graph {
        lines: Vec<Line>,
        mirrored: bool,
    },
    /// A picture of a layout: its windows as shares of the part, of which the first stands out.
    Preview {
        areas: Vec<[f32; 4]>,
        ink: Ink,
    },
    /// A picture of Quartz's own, as large as fits.
    Symbol {
        symbol: Symbol,
        ink: Ink,
    },
    /// A stretch of a scale, from 0 to 1, in these colours from its start to its end, with a dot for one place on it.
    Range {
        from: f32,
        to: f32,
        stops: Vec<Rgb>,
        dot: Option<f32>,
    },
    /// Pictures that are PNG files, side by side, cut to the part: the squares of a map. In `dim` they're grey, and dark
    /// where they were light.
    Tiles {
        images: Vec<Tile>,
        dim: bool,
    },
    /// A field of values that changes over time, smoothed from a small grid and going round. Without animations only its
    /// first moment shows.
    Film(Box<Film>),
    /// Where something will be once it has come: a shape of its ground that breathes.
    Skeleton,
    /// A text on a ground that lights up under the pointer.
    Row {
        text: String,
        size: f32,
        ink: Ink,
    },
    /// A line to type in, with a `hint` while it's empty. The caret is so many letters from its start, like the other end of what's
    /// selected, and isn't there while nobody types.
    Field {
        text: String,
        hint: String,
        size: f32,
        caret: Option<(usize, usize)>,
        /// Nobody can make anything of what's in it.
        wrong: bool,
    },
}

impl Look {
    /// The same but for what a plain text says, which changes all the time in some.
    fn is_like(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Text { text, .. }, Self::Text { .. }) => {
                let mut other = other.clone();
                if let Self::Text { text: said, .. } = &mut other {
                    said.clone_from(text);
                }
                *self == other
            }
            (
                Self::Number { size, ink, .. },
                Self::Number {
                    size: s, ink: i, ..
                },
            ) => size == s && ink == i,
            (Self::Icon { .. }, Self::Icon { .. }) => true,
            // Or the wave would start over at each pause.
            (Self::Flow { .. }, Self::Flow { .. }) => true,
            (Self::Meter { ink, .. }, Self::Meter { ink: other, .. }) => ink == other,
            (Self::Field { size, .. }, Self::Field { size: other, .. }) => size == other,
            // As another one it would fade in over the old one, and both together are brighter.
            (
                Self::Graph { lines, mirrored },
                Self::Graph {
                    lines: others,
                    mirrored: other,
                },
            ) => {
                let inks = |lines: &[Line]| lines.iter().map(|line| line.ink).collect::<Vec<_>>();
                mirrored == other && inks(lines) == inks(others)
            }
            // Another one would fade over the old one, with its knob twice: the colours can change while it's dragged.
            (Self::Track { .. }, Self::Track { .. }) => true,
            _ => self == other,
        }
    }
}

/// One square of `Look::Tiles`, at this place on the part.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Tile {
    pub at: Rect,
    #[serde(with = "crate::remote::base64")]
    pub png: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Film {
    pub columns: u32,
    pub rows: u32,
    /// Each a value for each place, row by row, and what's written at the bottom left while it shows.
    pub frames: Vec<(String, Vec<u8>)>,
    /// Which colour a value is, and how much of it can be seen, between these.
    pub ramp: Vec<(u8, Rgb, u8)>,
    /// All of them once.
    pub seconds: f32,
    /// What a line along the bottom says on the way, as far apart as they're along it: the first and last at its ends, and
    /// the one for where it's got to over its knob. Without any, each frame's is written at the bottom left.
    pub line: Vec<String>,
}

/// A value that can be moved.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Slide {
    /// From 0 to `end`.
    pub value: f32,
    pub end: f32,
    /// By an arrow key, and by a page key or a step of the wheel.
    pub step: f32,
    pub page: f32,
    /// The value in words.
    pub said: String,
    /// The wheel over it scrolls and leaves it as it is.
    #[serde(default)]
    pub still: bool,
}

impl Slide {
    /// From 0 to 1.
    pub fn part(&self) -> f32 {
        (self.value / self.end.max(f32::MIN_POSITIVE)).clamp(0.0, 1.0)
    }
}

/// What it is to a screen reader, and to the keyboard.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Role {
    /// Only there to be seen.
    None,
    Text,
    Button,
    Toggle(bool),
    /// One of several, of which one is chosen.
    Choice(bool),
    Slider(Slide),
    /// A place that's moved in two directions.
    Disc(Spot),
    /// With what's in it.
    Edit(String),
}

/// What using a part does, and to which thing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// The owner's yes or no to a widget, by its name.
    Allow(String, bool),
    /// Gives the workspace this layout. The one it has already puts moved windows back.
    Layout(Layout),
    /// Turns auto tiling on or off for the workspace alone.
    TileHere(bool),
    /// Turns auto tiling on.
    Tiling,
    MasterSize,
    ResetWindows,
    UseDefault,
    TilingSettings,
    /// Something of the open widget's own, as it wrote it.
    Widget(String),
    /// The same of another one, whose card is on the flyout.
    Of(Item, String),
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Part {
    /// Stays the same as long as it's about the same thing.
    pub id: String,
    pub rect: Rect,
    pub look: Look,
    /// What it's called by a screen reader.
    pub name: String,
    pub role: Role,
    pub act: Option<Act>,
    /// What a click does, for what only shows a sign that doesn't say it by itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tip: Option<String>,
    /// The row it's on, which is the id of what's a [`Look::Row`] there. A row is dragged up and down with all that's on it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<String>,
    /// Comes in from the side with another page.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub slides: bool,
}

/// Only what's a widget's own crosses from one that isn't built in: it can't have Quartz do anything else by a click.
impl serde::Serialize for Act {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Widget(does) => to.serialize_str(does),
            _ => Err(serde::ser::Error::custom(
                "only a widget's own acts can be sent",
            )),
        }
    }
}

impl<'de> serde::Deserialize<'de> for Act {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        <String as serde::Deserialize>::deserialize(from).map(Self::Widget)
    }
}

impl Part {
    pub fn slide(&self) -> Option<&Slide> {
        match &self.role {
            Role::Slider(slide) => Some(slide),
            _ => None,
        }
    }

    /// Whether holding it down and moving changes something.
    pub fn drags(&self) -> bool {
        matches!(self.role, Role::Slider(_) | Role::Disc(_))
    }

    /// What a click does, in a word, for what only shows a sign.
    pub fn tip(&self) -> Option<&str> {
        if self.tip.is_some() {
            return self.tip.as_deref();
        }
        Some(match (self.act.as_ref()?, &self.role, &self.look) {
            // A round speaker or microphone that's on or off mutes, whosever it is.
            (
                _,
                Role::Toggle(on),
                Look::Round {
                    sign: Sign::Speaker(_) | Sign::SpeakerOff | Sign::Mic | Sign::MicOff,
                    ..
                },
            ) => {
                if *on {
                    "Unmute"
                } else {
                    "Mute"
                }
            }
            (Act::Widget(_) | Act::Of(..), _, Look::Round { sign, .. }) => match sign {
                Sign::Play => "Play",
                Sign::Pause => "Pause",
                Sign::Previous => "Previous",
                Sign::Next => "Next",
                _ => return None,
            },
            (Act::Layout(layout), ..) => layout.name(),
            (Act::Widget(_), _, Look::Icon { .. }) => &self.name,
            _ => return None,
        })
    }

    /// Everything the light of a part falls on, for the outline of the keyboard.
    pub fn whole(&self) -> Rect {
        let rect = self.rect;
        match self.look {
            Look::Press { lights, .. } => Rect::new(
                rect.x + lights.x,
                rect.y + lights.y,
                lights.width,
                lights.height,
            ),
            _ => rect,
        }
    }

    /// Whether a part of the same id can go on as this one by moving and changing its value.
    pub fn is_like(&self, other: &Self) -> bool {
        self.look.is_like(&other.look)
            && (self.rect.width, self.rect.height) == (other.rect.width, other.rect.height)
            && std::mem::discriminant(&self.role) == std::mem::discriminant(&other.role)
            && (self.slide().is_some()
                || matches!(self.role, Role::Edit(_))
                || self.role == other.role)
    }
}

/// Everything on a flyout, from the back to the front, in the order the keyboard goes through it.
#[derive(Clone, Debug, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct Sheet {
    pub width: f32,
    pub height: f32,
    pub parts: Vec<Part>,
    /// Which of several pages is on it, for a new one to come in from the side it's on.
    pub turned: i32,
    /// Where the wheel turns those pages. With such a place the arrows and page keys do too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pages: Option<Rect>,
}

impl Sheet {
    pub fn find(&self, id: &str) -> Option<&Part> {
        self.parts.iter().find(|part| part.id == id)
    }

    /// What a click at this place is for.
    pub fn hit(&self, x: f32, y: f32) -> Option<&Part> {
        self.parts
            .iter()
            .rev()
            .find(|part| part.act.is_some() && part.rect.contains(x, y))
    }

    /// The next part that does something, or the one before, starting over at either end.
    pub fn after(&self, id: Option<&str>, back: bool) -> Option<&Part> {
        let stops: Vec<_> = self
            .parts
            .iter()
            .filter(|part| part.act.is_some())
            .collect();
        let at = id.and_then(|id| stops.iter().position(|part| part.id == id));
        let next = match (at, back) {
            (None, false) => 0,
            (None, true) => stops.len().checked_sub(1)?,
            (Some(at), false) => (at + 1) % stops.len(),
            (Some(at), true) => (at + stops.len() - 1) % stops.len(),
        };
        stops.get(next).copied()
    }

    /// How far to scroll for a place to be seen, from where it's scrolled to now.
    pub fn reveal(&self, rect: Rect, scroll: f32, view: f32) -> f32 {
        const AROUND: f32 = 14.0;
        const NEAR: f32 = 40.0;
        let least = rect.bottom() + AROUND - view;
        let most = rect.y - AROUND;
        let end = (self.height - view).max(0.0);
        // This close to either end, the title or the room there shows as well.
        match scroll.max(least).min(most) {
            to if to < NEAR => 0.0,
            to if to > end - NEAR => end,
            to => to,
        }
    }
}

/// What a key does in a flyout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Move {
    Close,
    Next,
    Before,
    /// Uses the part that has the focus.
    Use,
    /// Sets it to this value.
    To(f32),
    /// Moves a disc to this place.
    At(f32, f32),
}

/// As Windows numbers them.
mod keys {
    pub const TAB: u16 = 0x09;
    pub const ENTER: u16 = 0x0d;
    pub const ESCAPE: u16 = 0x1b;
    pub const SPACE: u16 = 0x20;
    pub const PAGE_UP: u16 = 0x21;
    pub const PAGE_DOWN: u16 = 0x22;
    pub const END: u16 = 0x23;
    pub const HOME: u16 = 0x24;
    pub const LEFT: u16 = 0x25;
    pub const UP: u16 = 0x26;
    pub const RIGHT: u16 = 0x27;
    pub const DOWN: u16 = 0x28;
}

/// `on` is the part with the focus.
pub fn key(on: Option<&Part>, key: u16, shift: bool) -> Option<Move> {
    use keys::*;
    let slide = on.and_then(Part::slide);
    let by = |step: f32| slide.map(|slide| Move::To((slide.value + step).clamp(0.0, slide.end)));
    let (step, page) = slide.map_or((0.0, 0.0), |slide| (slide.step, slide.page));
    if let Some(Role::Disc(spot)) = on.map(|part| &part.role) {
        let way = match key {
            LEFT => Some((-1.0, 0.0)),
            RIGHT => Some((1.0, 0.0)),
            UP => Some((0.0, -1.0)),
            DOWN => Some((0.0, 1.0)),
            _ => None,
        };
        if let Some((x, y)) = way {
            let from = spot.at.unwrap_or_default();
            let (x, y) = crate::disc::within((from.0 + x * spot.step, from.1 + y * spot.step));
            return Some(Move::At(x, y));
        }
        if matches!(key, ENTER | SPACE) {
            return None;
        }
    }
    match key {
        ESCAPE => Some(Move::Close),
        TAB if shift => Some(Move::Before),
        TAB => Some(Move::Next),
        RIGHT | UP if slide.is_some() => by(step),
        LEFT | DOWN if slide.is_some() => by(-step),
        PAGE_UP => by(page),
        PAGE_DOWN => by(-page),
        HOME => by(f32::MIN),
        END => by(f32::MAX),
        RIGHT | DOWN => Some(Move::Next),
        LEFT | UP => Some(Move::Before),
        ENTER | SPACE => on.filter(|_| slide.is_none()).map(|_| Move::Use),
        _ => None,
    }
}

/// How many pages a key turns, with 0 for back to the first one: a line up or down is as many as twelve.
pub fn turns(key: u16) -> Option<i32> {
    use keys::*;
    Some(match key {
        PAGE_UP | LEFT => -1,
        PAGE_DOWN | RIGHT => 1,
        UP => -12,
        DOWN => 12,
        HOME => 0,
        _ => return None,
    })
}

/// How far a key moves a flyout with nothing on it to go to, at a height that shows `view` of it.
pub fn scrolls(key: u16, view: f32) -> Option<f32> {
    use keys::*;
    const LINE: f32 = 40.0;
    Some(match key {
        UP => -LINE,
        DOWN => LINE,
        PAGE_UP => -view,
        PAGE_DOWN => view,
        HOME => f32::MIN,
        END => f32::MAX,
        _ => return None,
    })
}

/// An area of the screen: left, top, right and bottom.
pub type Area = [i32; 4];

/// Where one of this size goes, `gap` away from the bar and `gap` from the ends of the screen at least: around `middle`, on
/// the side of the bar that's away from its edge. One that's too tall is cut to what fits.
pub fn place(
    screen: Area,
    bar: (i32, i32),
    edge: Edge,
    middle: i32,
    (width, height): (i32, i32),
    gap: i32,
) -> Area {
    let [left, top, right, bottom] = screen;
    let most = match edge {
        Edge::Top => bottom - gap - (bar.1 + gap),
        Edge::Bottom => bar.0 - gap - (top + gap),
    };
    let height = height.min(most.max(1));
    let x = (middle - width / 2)
        .min(right - gap - width)
        .max(left + gap);
    let y = match edge {
        Edge::Top => bar.1 + gap,
        Edge::Bottom => bar.0 - gap - height,
    };
    [x, y, x + width, y + height]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(id: &str, y: f32, role: Role) -> Part {
        let act = !matches!(role, Role::Text | Role::None);
        Part {
            id: id.into(),
            rect: Rect::new(10.0, y, 100.0, 20.0),
            look: Look::Tile { lit: false },
            name: String::new(),
            role,
            act: act.then(|| Act::Widget(id.into())),
            tip: None,
            of: None,
            slides: false,
        }
    }

    fn sheet() -> Sheet {
        let slide = Slide {
            value: 98.0,
            end: 100.0,
            step: 1.0,
            page: 5.0,
            said: String::new(),
            still: false,
        };
        Sheet {
            width: 120.0,
            height: 300.0,
            turned: 0,
            pages: None,
            parts: vec![
                part("ground", 0.0, Role::None),
                part("mute", 0.0, Role::Toggle(false)),
                part("text", 40.0, Role::Text),
                part("level", 40.0, Role::Slider(slide)),
                part("use", 200.0, Role::Choice(true)),
            ],
        }
    }

    #[test]
    fn it_opens_beside_the_bar_and_stays_on_the_monitor() {
        let left_of_main = [-1920, 0, 0, 1040];
        let at = |edge, bar, middle, size| place(left_of_main, bar, edge, middle, size, 8);
        let size = (300, 200);
        assert_eq!(
            at(Edge::Top, (8, 48), -900, size),
            [-1050, 56, -750, 256],
            "under a bar at the top"
        );
        assert_eq!(
            at(Edge::Bottom, (992, 1032), -900, size),
            [-1050, 784, -750, 984]
        );
        assert_eq!(at(Edge::Top, (8, 48), -20, size)[2], -8);
        assert_eq!(at(Edge::Top, (8, 48), -1900, size)[0], -1912);
        // Too tall, it ends where the monitor does, and too wide, it starts there.
        let whole = at(Edge::Top, (8, 48), -900, (3000, 3000));
        assert_eq!((whole[0], whole[1], whole[3]), (-1912, 56, 1032));
        let whole = at(Edge::Bottom, (992, 1032), -900, (300, 3000));
        assert_eq!((whole[1], whole[3]), (8, 984));
    }

    #[test]
    fn every_text_can_be_read_in_every_theme() {
        use crate::presets::PRESETS;
        for theme in &PRESETS {
            for tint in [None, Some(0.9), Some(1.0)] {
                let mut grounds = grounds(theme, tint);
                let lit = lit(theme, &grounds);
                // Its sign and its name stand out too.
                assert!(lit >= 0.07, "{} {tint:?}: {lit}", theme.name);
                for ground in &grounds {
                    assert!(theme.text.contrast(ground.mix(theme.accent, lit)) >= 4.5);
                }
                let strong = [theme.accent, theme.text, theme.icon];
                for ground in strong {
                    for (text, enough) in [(true, 4.5), (false, 3.0)] {
                        let ink = over(theme, &[ground], text);
                        assert!(ink.contrast(ground) >= enough, "{}", theme.name);
                    }
                }
                grounds.push(theme.bg);
                for ink in [
                    Ink::Text,
                    Ink::Quiet,
                    Ink::Accent,
                    Ink::Start,
                    Ink::End,
                    Ink::Alert,
                ] {
                    let rgb = ink.on(theme, &grounds);
                    for ground in &grounds {
                        let contrast = rgb.contrast(*ground);
                        assert!(
                            contrast >= 4.5,
                            "{} {tint:?} {ink:?}: {contrast}",
                            theme.name
                        );
                    }
                }
            }
        }
        // One that's fine stays as it is.
        let mocha = PRESETS
            .iter()
            .find(|t| t.name == "catppuccin-mocha")
            .unwrap();
        assert_eq!(Ink::End.on(mocha, &grounds(mocha, None)), mocha.volume_end);
    }

    #[test]
    fn a_click_goes_to_the_frontmost_part_that_does_something() {
        let sheet = sheet();
        let hit = |x, y| sheet.hit(x, y).map(|part| part.id.as_str());
        assert_eq!(hit(20.0, 5.0), Some("mute"));
        assert_eq!(hit(20.0, 45.0), Some("level"));
        assert_eq!(hit(20.0, 100.0), None);
        assert_eq!(hit(5.0, 5.0), None);
    }

    #[test]
    fn keys_go_through_it_and_use_what_they_are_on() {
        use super::keys::*;
        let sheet = sheet();
        let next = |id, back| sheet.after(id, back).unwrap().id.as_str();
        assert_eq!(
            [None, Some("mute"), Some("level"), Some("use"), Some("gone")]
                .map(|id| (next(id, false), next(id, true))),
            [
                ("mute", "use"),
                ("level", "use"),
                ("use", "mute"),
                ("mute", "level"),
                ("mute", "use")
            ]
        );
        assert!(Sheet::default().after(None, false).is_none());
        assert!(Sheet::default().after(None, true).is_none());

        let on = |id, code| key(sheet.find(id), code, false);
        assert_eq!(on("mute", ENTER), Some(Move::Use));
        assert_eq!(on("use", SPACE), Some(Move::Use));
        assert_eq!(on("mute", DOWN), Some(Move::Next));
        assert_eq!(on("mute", LEFT), Some(Move::Before));
        assert_eq!(on("mute", HOME), None);
        assert_eq!(on("level", TAB), Some(Move::Next));
        assert_eq!(on("level", RIGHT), Some(Move::To(99.0)));
        assert_eq!(on("level", DOWN), Some(Move::To(97.0)));
        assert_eq!(on("level", PAGE_DOWN), Some(Move::To(93.0)));
        assert_eq!(on("level", HOME), Some(Move::To(0.0)));
        assert_eq!(on("level", END), Some(Move::To(100.0)));
        assert_eq!(on("level", ENTER), None);
        assert_eq!(on("level", UP), Some(Move::To(99.0)));
        assert_eq!(key(None, ENTER, false), None);
        assert_eq!(key(None, ESCAPE, false), Some(Move::Close));
        assert_eq!(key(None, TAB, true), Some(Move::Before));
    }

    #[test]
    fn it_scrolls_no_more_than_it_takes_to_see_something() {
        let sheet = sheet();
        let to = |y, scroll| sheet.reveal(Rect::new(0.0, y, 10.0, 20.0), scroll, 100.0);
        assert_eq!(to(50.0, 0.0), 0.0);
        assert_eq!(to(200.0, 0.0), 134.0);
        assert_eq!(to(280.0, 0.0), 200.0);
        assert_eq!(to(60.0, 134.0), 46.0);
        assert_eq!(to(0.0, 134.0), 0.0);
    }

    #[test]
    fn a_part_goes_on_as_another_value_but_not_as_another_thing() {
        let sheet = sheet();
        let level = sheet.find("level").unwrap();
        let mut moved = level.clone();
        moved.rect.y += 30.0;
        if let Role::Slider(slide) = &mut moved.role {
            slide.value = 3.0;
        }
        assert!(level.is_like(&moved));
        assert_eq!(moved.slide().unwrap().part(), 0.03);
        moved.rect.width += 1.0;
        assert!(!level.is_like(&moved));
        let mut mute = sheet.find("mute").unwrap().clone();
        mute.role = Role::Toggle(true);
        assert!(!sheet.find("mute").unwrap().is_like(&mute));
        let say = |text: &str, size| Part {
            look: Look::Text {
                text: text.into(),
                size,
                bold: false,
                ink: Ink::Text,
                align: 0.0,
            },
            ..mute.clone()
        };
        assert!(say("0:01", 9.0).is_like(&say("0:02", 9.0)));
        assert!(!say("0:01", 9.0).is_like(&say("0:01", 8.0)));
        // A wave that pauses or goes on is the same one, or it would start over.
        let flow = |moving| Part {
            look: Look::Flow { moving },
            ..mute.clone()
        };
        assert!(flow(true).is_like(&flow(false)));
        let graph = |up, ink| Part {
            look: Look::Graph {
                lines: vec![Line {
                    points: vec![(0.0, 0.5), (1.0, up)],
                    ink,
                }],
                mirrored: false,
            },
            ..mute.clone()
        };
        assert!(graph(0.1, Ink::Accent).is_like(&graph(0.9, Ink::Accent)));
        assert!(!graph(0.1, Ink::Accent).is_like(&graph(0.1, Ink::Second)));
    }

    #[test]
    fn a_track_whose_colours_change_stays_the_same_part() {
        // A new one would fade over the old one while it's dragged, with its knob twice.
        let track = |end| Look::Track {
            stops: vec![Rgb(0), Rgb(end)],
        };
        assert!(track(1).is_like(&track(2)));
    }

    #[test]
    fn arrows_move_the_place_on_a_disc_and_keep_it_on_it() {
        let mut disc = part("disc", 0.0, Role::None);
        disc.role = Role::Disc(Spot {
            at: Some((0.0, -0.96)),
            step: 0.08,
            said: String::new(),
        });
        assert_eq!(key(Some(&disc), 0x26, false), Some(Move::At(0.0, -1.0)));
        assert_eq!(key(Some(&disc), 0x0d, false), None);
    }

    #[test]
    fn keys_turn_pages() {
        use keys::*;
        let all = [LEFT, PAGE_DOWN, UP, DOWN, HOME, ENTER].map(turns);
        assert_eq!(all, [Some(-1), Some(1), Some(-12), Some(12), Some(0), None]);
    }
}
