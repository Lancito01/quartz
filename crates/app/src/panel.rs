//! The settings window. It's built from `form::pages()`, exists only while it's open, and never changes a setting itself: it
//! asks for it, and shows what became of it like everything else does.

mod drag;
mod hidden;
mod hint;
mod looks;
mod question;
mod ring;
mod spoken;
mod tiling;
#[cfg(test)]
mod worked;

use crate::{
    access::{Access, Wish},
    bar_map::{Look, Map},
    clipboard,
    keys::label,
    shell::held,
    tip::Tip,
    typing::{Line, compose_at},
    view::Leaving,
};
use drag::Drag;
use hidden::Hidden;
pub use hint::Hint;
use quartz_core::{
    color::{NOTICE, NOTICE_QUIET, Rgb},
    field::{self, Field},
    form::{self, Action, Control, pages},
    keys::{Combo, Recorded, Shortcut, record},
    panel::{
        DOCK, HEADER, HEIGHT, Held, INSET, KEY, KEY_CLEAR, Layout, Rect, RowPlace, SMALL, TAB_GAP,
        TAB_ICON, TEXT, Target, WIDTH, layout, tiles,
    },
    presets::{PALETTES, PRESETS, Palette, Theme},
    settings::{Animations, Arrangement, Backdrop, Edge, Item, Settings, Skin},
    tiling::{Layout as Way, Named, Options, Tiling, layouts::Size},
};
use quartz_gfx::{
    color, effects,
    moves::{Mover, OPACITY, Sprung, X},
    outline::Shape,
    paint::{Icon, Painter},
    shapes::Round,
};
use question::Question;
use ring::Ring;
use serde_json::{Value, json};
use windows::{
    UI::Composition::{ContainerVisual, Desktop::DesktopWindowTarget, SpriteVisual},
    Win32::{
        Foundation::{HWND, RECT},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::DestroyWindow},
    },
};
use windows_core::{Interface, Result, h};
use windows_numerics::{Vector2, Vector3};

pub enum Input {
    Move(i32, i32),
    Leave,
    Down(i32, i32),
    Up(i32, i32),
    /// The right button came up.
    Right(i32, i32),
    /// The pointer was taken away in the middle of something.
    Lost,
    Wheel(i32),
    /// A key went down, with what's held.
    Key(Combo),
    /// One came up, and this is what's still held.
    KeyUp(Combo),
    /// What was typed, by whatever keyboard.
    Letter(char),
    /// Another window has the keyboard now.
    Blur,
    Close,
    /// A program that works the window for someone wants something done.
    Wish(String, Wish),
    /// It's on a monitor with another scaling.
    Scale(f32, RECT),
}

/// What the owner wants done.
pub enum Ask {
    Set(&'static str, Value),
    /// Several at once, as one step back.
    SetAll(Vec<(&'static str, Value)>),
    Do(Action),
    Close,
}

/// What it shows, wherever it came from.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Shown {
    pub settings: Settings,
    /// Whether the main bar shows the light side of the palette, which this window goes along with.
    pub light: Option<bool>,
    /// How light it is behind this window, where that's watched.
    pub behind: Option<f32>,
    /// What's wrong with the file.
    pub problem: Option<String>,
    /// The value and the name of each monitor.
    pub monitors: Vec<(String, String)>,
    /// Like `C:\\`.
    pub drives: Vec<String>,
    /// What's wrong with the keys that are set.
    pub keys: Vec<(Shortcut, String)>,
    /// What to say under a line of text, by its path: what came of it, and whether that's something wrong.
    pub lines: Vec<(&'static str, (String, bool))>,
    /// What's on the buttons of widgets, if not as their files say.
    pub buttons: Vec<(Action, &'static str)>,
    /// What can have a layout of its own, and which of them shows.
    pub places: Vec<Named>,
    pub place: usize,
    /// As in the file, where `settings` has what counts at that place.
    pub tiling: Tiling,
    pub trouble: Option<String>,
    /// The installed fonts.
    pub fonts: std::rc::Rc<[String]>,
    /// What's wrong with the file, and what importing one would change, with what deserves a second look marked.
    pub mistakes: Vec<String>,
    pub import: Vec<(String, bool)>,
    /// What to say about a newer version, if there is one, and whether it's on its way.
    pub update: Vec<(String, bool)>,
    pub updating: bool,
    /// What to say about some settings, and which can't be changed now.
    pub hints: Vec<Hint>,
    /// Parts that are on, but aren't on the bar now, and why.
    pub idle: Vec<(Item, String)>,
    /// Whether Quartz starts with Windows, which isn't in the file.
    pub startup: bool,
    /// What the window itself keeps: the colour being picked, as hue, saturation and lightness, and the unfolded fonts.
    pub color: Option<usize>,
    pub hsl: [f32; 3],
    pub unfolded: bool,
}

enum Widget {
    Toggle {
        track: Round,
        knob: Round,
    },
    Choice {
        bead: Option<Round>,
        names: Vec<SpriteVisual>,
        current: Option<usize>,
    },
    Slider {
        fill: Round,
        knob: Round,
        number: SpriteVisual,
        value: f64,
    },
    Themes(Ring),
    Layouts {
        pictures: Vec<SpriteVisual>,
        ring: Ring,
        look: (Options, Size),
    },
    Key {
        groove: Round,
        /// What it's for, which makes room for a line under it.
        name: SpriteVisual,
        text: SpriteVisual,
        caret: SpriteVisual,
        cross: SpriteVisual,
        line: SpriteVisual,
        look: KeyLook,
    },
    Button,
    Field {
        mark: SpriteVisual,
    },
    /// It's on the page itself, as it stays while the rows under it change.
    Map,
    Hidden(Hidden),
}

/// What the control for a key says, or a line of text.
#[derive(Clone, Debug, PartialEq)]
struct KeyLook {
    text: String,
    set: bool,
    recording: bool,
    /// Where the next letter goes, in a line of text. Those start at the left, and keys are in the middle.
    /// With the other end of what's selected.
    caret: Option<(usize, usize)>,
    line_of_text: bool,
    /// Under its name, and whether that's something wrong.
    line: Option<(String, bool)>,
}

impl KeyLook {
    /// None for a row that isn't a field.
    fn of_row(
        row: &form::Row,
        shown: &Shown,
        typing: Option<&Field>,
        recording: Option<&Recording>,
    ) -> Option<Self> {
        let mut look = match row.control {
            Control::Text(empty) => Self::of_text(row.path, empty, shown, typing),
            _ => Self::of(row.path, shown, recording)?,
        };
        if look.line.is_none() && !row.note.is_empty() {
            look.line = Some((row.note.into(), false));
        }
        Some(look)
    }

    fn of_text(path: &str, empty: &str, shown: &Shown, typing: Option<&Field>) -> Self {
        let text = typing.map_or_else(|| text_of(&shown.read(path)), |field| field.text.clone());
        let set = !text.is_empty();
        let line = match typing {
            Some(_) => Some(("Enter sets it, Esc leaves it as it was".into(), false)),
            None => {
                let mut lines = shown.lines.iter();
                lines
                    .find(|(of, _)| *of == path)
                    .map(|(_, line)| line.clone())
            }
        };
        Self {
            text: if set || typing.is_some() {
                text
            } else {
                empty.into()
            },
            // A colour's code is always there, with nothing to take away until it's been changed.
            set: set && (path != "colour.hex" || shown.is_own()),
            recording: typing.is_some(),
            caret: typing.map(|field| (field.caret, field.anchor)),
            line_of_text: true,
            line,
        }
    }

    /// None for a row that isn't a key.
    fn of(path: &str, shown: &Shown, recording: Option<&Recording>) -> Option<Self> {
        let shortcut = Shortcut::ALL.into_iter().find(|s| s.path() == path)?;
        let combo = shown.settings.keys.of(shortcut);
        if let Some(recording) = recording {
            let text = match recording.held {
                Combo { key: 0, .. } if recording.held == Combo::default() => {
                    "Press the keys".into()
                }
                held => format!("{}+…", label(held)),
            };
            let line = match &recording.refused {
                Some(why) => (sentence(why), true),
                None if combo.is_some() => ("Esc keeps it, Backspace clears it".into(), false),
                None => ("Esc stops".into(), false),
            };
            return Some(Self {
                text,
                set: combo.is_some(),
                recording: true,
                caret: None,
                line_of_text: false,
                line: Some(line),
            });
        }
        let problem = shown.keys.iter().find(|(other, _)| *other == shortcut);
        Some(Self {
            text: combo.map_or("Set a key".into(), label),
            set: combo.is_some(),
            recording: false,
            caret: None,
            line_of_text: false,
            line: problem.map(|(_, text)| (text.clone(), true)),
        })
    }
}

fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

/// A key that's being set.
struct Recording {
    row: usize,
    /// What's held so far.
    held: Combo,
    /// Why the last one wasn't taken.
    refused: Option<String>,
}

/// A line that's being typed.
struct Typing {
    path: &'static str,
    field: Field,
}

/// A page, which moves in and out as a whole.
struct Page {
    root: ContainerVisual,
    /// Everything that scrolls.
    scroller: ContainerVisual,
    /// The rows.
    body: ContainerVisual,
    map: Option<Map>,
    scroll: Sprung,
    thumb: Option<Round>,
    widgets: Vec<Widget>,
    layout: Layout,
}

struct Tab {
    x: Sprung,
    /// In its own colour, and on the bead.
    icons: [SpriteVisual; 2],
    name: SpriteVisual,
}

/// What stays while pages come and go.
struct Frame {
    root: ContainerVisual,
    pages: ContainerVisual,
    header: ContainerVisual,
    /// The colour over the glass.
    ground: windows::UI::Composition::CompositionColorBrush,
    bead: Round,
    tabs: Vec<Tab>,
}

pub struct Panel {
    pub window: HWND,
    _target: DesktopWindowTarget,
    mover: Mover,
    painter: Painter,
    everything: ContainerVisual,
    leaving: Leaving,
    shown: Shown,
    index: usize,
    picked: Item,
    frame: Frame,
    page: Page,
    tall: f32,
    pointer: Option<(f32, f32)>,
    hover: Option<Target>,
    pressed: Option<Target>,
    drag: Option<Drag>,
    question: Option<Question>,
    recording: Option<Recording>,
    typing: Option<Typing>,
    /// Shown only once the keyboard is used.
    focus: Option<Target>,
    /// The pointer is down on a colour's field or lightness.
    holding: bool,
    /// The window isn't in the picked colour yet. It's made again for that once the colour is let go.
    stale: bool,
    access: Access,
    glow: Option<(ContainerVisual, SpriteVisual)>,
    ring: Option<(ContainerVisual, SpriteVisual)>,
    /// What's said, about which place, in a window of its own.
    tip: Option<((String, Rect), Option<Tip>)>,
    /// Two that can be one piece were just put beside each other, so it's said what can be done with them.
    offers_join: bool,
}

impl Drop for Panel {
    fn drop(&mut self) {
        unsafe { _ = DestroyWindow(self.window) };
    }
}

pub fn item_icon(item: Item) -> Icon {
    match item {
        Item::Gear => Icon::Gear,
        _ => item
            .widget()
            .map_or(Icon::Window, |spec| Icon::Drawn(spec.icon)),
    }
}

/// Whether it's on the card that stands out on top of every page.
fn is_notice(row: &form::Row) -> bool {
    row.path.starts_with("update.")
}

/// What's on a button, which can be about how things are.
fn button_text(action: Action, text: &'static str, shown: &Shown) -> &'static str {
    match action {
        Action::Widget(..) => {
            let said = shown.buttons.iter().find(|one| one.0 == action);
            said.map_or(text, |one| one.1)
        }
        Action::Update if shown.updating => "Wait…",
        _ => text,
    }
}

/// The values a control offers, as text, and their names.
fn offers(control: &Control, shown: &Shown) -> Vec<(String, String)> {
    let owned = |options: &[(&str, &str)]| {
        options
            .iter()
            .map(|(value, name)| ((*value).to_owned(), (*name).to_owned()))
            .collect()
    };
    let part = |item| (text_of(&json!(item)), form::item_name(item).to_owned());
    match control {
        Control::Choice(options) => owned(options),
        Control::Shades(light) => Palette::of(&shown.settings.theme.preset)
            .map_or(&[][..], |palette| palette.sides()[usize::from(*light)])
            .iter()
            .map(|(name, label)| ((*name).to_owned(), (*label).to_owned()))
            .collect(),
        Control::Themes => PALETTES
            .iter()
            .map(|palette| (palette.id.to_owned(), palette.name.to_owned()))
            .collect(),
        Control::Monitors => shown.monitors.clone(),
        Control::Layouts => shown.layouts(),
        Control::Places => {
            let places = shown.places.iter();
            places
                .map(|place| (place.id.clone(), place.name.clone()))
                .collect()
        }
        Control::Own if shown.place > 0 => owned(&[("own", "")]),
        Control::Drives => shown
            .drives
            .iter()
            .map(|drive| (drive.clone(), drive.trim_end_matches('\\').to_owned()))
            .collect(),
        Control::Key | Control::Text(_) => owned(&[("record", ""), ("clear", "")]),
        Control::Colors | Control::Field | Control::Refs | Control::Fonts | Control::Lines(_) => {
            shown.looks_offered(control)
        }
        Control::Hidden => shown.settings.in_the_box().into_iter().map(part).collect(),
        Control::Map => {
            let settings = &shown.settings;
            let groups = quartz_core::hidden::seen(&settings.arrangement, &settings.hidden());
            let items = groups.concat().into_iter().map(part);
            let groups = (1..=groups.len())
                .map(|number| (format!("group {number}"), format!("Group {number}")));
            items.chain(groups).collect()
        }
        _ => Vec::new(),
    }
}

fn names(control: &Control, shown: &Shown) -> Vec<String> {
    offers(control, shown)
        .into_iter()
        .map(|(_, name)| name)
        .collect()
}

fn text_of(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
}

/// Where the window goes on a monitor: in the middle of the area without the taskbar, with some room above and below. On one
/// that's too narrow everything is smaller than its scaling asks for.
pub fn place(work: RECT, scale: f32) -> (RECT, f32) {
    let (wide, tall) = (work.right - work.left, work.bottom - work.top);
    let scale = scale.min(wide as f32 / WIDTH).min(tall as f32 / 320.0);
    let height = ((HEIGHT * scale) as i32)
        .min(tall - (60.0 * scale) as i32)
        .max((320.0 * scale) as i32);
    let width = (WIDTH * scale) as i32;
    let (left, top) = (
        work.left + (wide - width) / 2,
        work.top + (tall - height) / 2,
    );
    let place = RECT {
        left,
        top,
        right: left + width,
        bottom: top + height,
    };
    (place, scale)
}

/// Draws one page, for `Panel` to keep.
pub struct Builder<'a> {
    pub mover: &'a Mover,
    painter: &'a Painter,
    pub theme: Theme,
    pub tone: Rgb,
}

impl Builder<'_> {
    pub fn px(&self, length: f32) -> f32 {
        self.painter.px(length)
    }

    pub fn round(
        &self,
        into: &ContainerVisual,
        rect: Rect,
        radius: f32,
        rgb: Rgb,
        alpha: f32,
    ) -> Result<Round> {
        let (x, y) = (self.px(rect.x), self.px(rect.y));
        let size = (self.px(rect.width), self.px(rect.height));
        Round::new(
            self.mover,
            into,
            (x, y),
            size,
            self.px(radius),
            color(rgb, alpha),
        )
    }

    /// Text around the height `y`: from `x`, or around it, or ending there, for `align` of 0, 0.5 and 1.
    pub fn text(
        &self,
        into: &ContainerVisual,
        text: &str,
        (size, bold): (f32, bool),
        rgb: Rgb,
        (x, y): (f32, f32),
        align: f32,
    ) -> Result<SpriteVisual> {
        let visual = self.mover.compositor.CreateSpriteVisual()?;
        self.write(&visual, text, (size, bold), rgb, (x, y), align)?;
        into.Children()?.InsertAtTop(&visual)?;
        Ok(visual)
    }

    /// How wide a text is.
    pub fn width(&self, text: &str, size: f32, bold: bool) -> f32 {
        let laid = self.painter.text(text, size, bold);
        laid.map_or(0.0, |laid| laid.width / self.painter.scale)
    }

    /// A triangle `tall` that points up at `tip`.
    pub fn arrow(
        &self,
        into: &ContainerVisual,
        (x, y): (f32, f32),
        tall: f32,
        rgb: Rgb,
    ) -> Result<()> {
        let size = self.px(tall);
        let surface = self.painter.surface(2.0 * size, size, |canvas| {
            let point = |x, y| Vector2 { X: x, Y: y };
            let corners = [point(size, 0.0), point(2.0 * size, size), point(0.0, size)];
            canvas.fill(&corners, rgb, 1.0)
        })?;
        let visual = self.mover.compositor.CreateSpriteVisual()?;
        visual.SetBrush(&self.painter.brush(&surface)?)?;
        visual.SetSize(Vector2 {
            X: 2.0 * size,
            Y: size,
        })?;
        visual.SetOffset(Vector3 {
            X: self.px(x) - size,
            Y: self.px(y),
            Z: 0.0,
        })?;
        into.Children()?.InsertAtTop(&visual)
    }

    pub fn icon(
        &self,
        into: &ContainerVisual,
        icon: Icon,
        (x, y): (f32, f32),
        size: f32,
        rgb: Rgb,
    ) -> Result<SpriteVisual> {
        let visual = self.mover.compositor.CreateSpriteVisual()?;
        let size = self.px(size);
        visual.SetSize(Vector2 { X: size, Y: size })?;
        visual.SetOffset(Vector3 {
            X: self.px(x),
            Y: self.px(y),
            Z: 0.0,
        })?;
        visual.SetBrush(
            &self.painter.brush(
                &self
                    .painter
                    .surface(size, size, |canvas| canvas.icon(icon, 0.0, 0.0, size, rgb))?,
            )?,
        )?;
        into.Children()?.InsertAtTop(&visual)?;
        Ok(visual)
    }

    fn write(
        &self,
        visual: &SpriteVisual,
        text: &str,
        (size, bold): (f32, bool),
        rgb: Rgb,
        (x, y): (f32, f32),
        align: f32,
    ) -> Result<()> {
        let laid = self.painter.text(text, size, bold)?;
        visual.SetBrush(&self.painter.text_brush(&laid, rgb)?)?;
        visual.SetSize(Vector2 {
            X: laid.width,
            Y: laid.height,
        })?;
        let scale = self.painter.scale;
        visual.SetOffset(Vector3 {
            X: (x * scale - laid.width * align).round(),
            Y: (y * scale - laid.height / 2.0).round(),
            Z: 0.0,
        })
    }

    /// As much of a text as there's room for.
    fn fit(&self, text: &str, (size, bold): (f32, bool), room: f32) -> Result<String> {
        let mut text = text.to_owned();
        while self.painter.text(&text, size, bold)?.width / self.painter.scale > room {
            text.truncate(text.char_indices().rev().nth(4).map_or(0, |(at, _)| at));
            text.push('…');
            if text.chars().count() < 6 {
                break;
            }
        }
        Ok(text)
    }

    /// An outline around a place, `out` away from it.
    fn outline(
        &self,
        into: &ContainerVisual,
        rect: Rect,
        out: f32,
        radius: f32,
        rgb: Rgb,
    ) -> Result<SpriteVisual> {
        let (width, height) = (
            self.px(rect.width + 2.0 * out),
            self.px(rect.height + 2.0 * out),
        );
        let radius = self.px(radius + out).min(height / 2.0);
        let line = self.px(2.0);
        let visual = self.mover.compositor.CreateSpriteVisual()?;
        let surface = self.painter.surface(width, height, |canvas| {
            canvas.rim(width, height, radius, line, rgb, 1.0, 1.0)
        })?;
        visual.SetBrush(&self.painter.brush(&surface)?)?;
        visual.SetSize(Vector2 {
            X: width,
            Y: height,
        })?;
        visual.SetOffset(Vector3 {
            X: self.px(rect.x - out),
            Y: self.px(rect.y - out),
            Z: 0.0,
        })?;
        into.Children()?.InsertAtTop(&visual)?;
        Ok(visual)
    }

    fn tile(
        &self,
        into: &ContainerVisual,
        rect: Rect,
        theme: &Theme,
        palette: &Palette,
    ) -> Result<()> {
        self.round(
            into,
            rect,
            12.0,
            theme.bg.mix(theme.volume_start, 0.38),
            1.0,
        )?;
        self.text(
            into,
            palette.name,
            (SMALL + 0.5, true),
            theme.text,
            (rect.x + 12.0, rect.y + 19.0),
            0.0,
        )?;
        // Which sides it has.
        let sides = [
            Icon::Moon,
            Icon::Weather(quartz_core::widget::Sky::Clear, true),
        ];
        let there = sides
            .into_iter()
            .zip(palette.sides())
            .filter(|(_, side)| !side.is_empty());
        for (at, (icon, _)) in there.collect::<Vec<_>>().into_iter().rev().enumerate() {
            let x = rect.end() - 23.0 - 16.0 * at as f32;
            self.icon(into, icon, (x, rect.y + 13.0), 12.0, theme.text)?;
        }
        // A small bar in its own colours.
        let bar = Rect::new(rect.x + 8.0, rect.y + 38.0, rect.width - 16.0, 25.0);
        self.round(into, bar, 10.0, theme.bg, 1.0)?;
        let dots = [
            theme.accent,
            theme.icon,
            theme.cpu,
            theme.memory,
            theme.ws[0],
            theme.ws[1],
        ];
        let step = (bar.width - 29.0) / (dots.len() - 1) as f32;
        for (index, rgb) in dots.into_iter().enumerate() {
            self.round(
                into,
                Rect::new(bar.x + 10.0 + index as f32 * step, bar.y + 8.0, 9.0, 9.0),
                4.5,
                rgb,
                1.0,
            )?;
        }
        Ok(())
    }
}

impl Panel {
    pub fn new(
        mover: &Mover,
        painter: &Painter,
        window: HWND,
        target: DesktopWindowTarget,
        shown: Shown,
        scale: f32,
        tall: i32,
        access: Access,
    ) -> Result<Self> {
        let (mut mover, painter) = (mover.clone(), painter.at(scale));
        let compositor = &mover.compositor;
        mover.animate = shown.settings.performance.animations != Animations::None;
        let everything = compositor.CreateContainerVisual()?;
        target.SetRoot(&everything)?;
        let tall = tall as f32 / scale;
        // One that can be one piece with another at first, as there's more to set of that.
        let joins = |item: &&Item| item.widget().is_some_and(|spec| spec.joins.is_some());
        let picked = Item::all()
            .iter()
            .find(joins)
            .copied()
            .unwrap_or(Item::Gear);
        let (frame, page) = open(&mover, &painter, &shown, (0, picked), 0.0, tall)?;
        everything.Children()?.InsertAtTop(&frame.root)?;
        Ok(Self {
            window,
            _target: target,
            mover,
            painter,
            everything,
            leaving: Leaving::default(),
            shown,
            index: 0,
            picked,
            frame,
            page,
            tall,
            pointer: None,
            hover: None,
            pressed: None,
            drag: None,
            question: None,
            recording: None,
            typing: None,
            focus: None,
            holding: false,
            stale: false,
            access,
            glow: None,
            ring: None,
            tip: None,
            offers_join: false,
        })
    }

    /// Everything again, for other colours or another scale. What was there stays under it until it's covered.
    fn rebuild(&mut self) -> Result<()> {
        let scroll = self.scroll();
        self.mover.animate = self.shown.settings.performance.animations != Animations::None;
        let (frame, page) = open(
            &self.mover,
            &self.painter,
            &self.shown,
            (self.index, self.picked),
            scroll,
            self.tall,
        )?;
        let old = std::mem::replace(&mut self.frame, frame);
        self.page = page;
        self.frame.root.SetOpacity(0.0)?;
        self.everything.Children()?.InsertAtTop(&self.frame.root)?;
        self.mover
            .ease(&self.frame.root.cast()?, OPACITY, 1.0, 0.18)?;
        self.leaving
            .cover(&self.everything, old.root.cast()?, &self.mover)?;
        self.settle()
    }

    /// Other rows on the same page. Those that stay are where they were, or go on to their new place, and a slider that's
    /// being dragged goes on being dragged. The map stays too, so that what's on it can go on moving.
    fn refill(&mut self) -> Result<()> {
        let body = self.mover.compositor.CreateContainerVisual()?;
        let layout = self.lay_out();
        let build = self.builder();
        let before = Some(&self.page.layout);
        let widgets = fill(&build, &body, (&layout, before), &self.shown, self.picked)?;
        self.page.scroller.Children()?.InsertAtBottom(&body)?;
        let old = std::mem::replace(&mut self.page.body, body);
        self.page.scroller.Children()?.Remove(&old)?;
        if let Some(thumb) = self.page.thumb.take() {
            self.page.root.Children()?.Remove(&thumb.visual)?;
        }
        let scroll = self.scroll().min(layout.reach(self.tall));
        let thumb = thumb(&self.builder(), &self.page.root, &layout, scroll, self.tall)?;
        let rows = &self.page.layout.rows;
        let moved = |target: Target| {
            let now = |row: usize| {
                let was = rows.get(row)?.row;
                let same =
                    |place: &RowPlace| (place.row.path, place.row.label) == (was.path, was.label);
                layout.rows.iter().position(same)
            };
            Some(match target {
                Target::Row(row) => Target::Row(now(row)?),
                Target::Option(row, option) => Target::Option(now(row)?, option),
                other => other,
            })
        };
        let focus = self.focus;
        self.pressed = self.pressed.and_then(moved);
        // Of one that went, `settle` finds what's near.
        self.focus = focus.map(|focus| moved(focus).unwrap_or(focus));
        (self.page.layout, self.page.widgets, self.page.thumb) = (layout, widgets, thumb);
        self.scroll_to(scroll)?;
        self.settle()
    }

    /// After the page changed: what was lit or pressed may be gone, and something else is under the pointer.
    fn settle(&mut self) -> Result<()> {
        let slides = self.slider(self.pressed).is_some();
        self.pressed = self.pressed.filter(|_| self.holding || slides);
        self.drag = None;
        self.recording = None;
        let rows = &self.page.layout.rows;
        self.typing
            .take_if(|typing| !rows.iter().any(|place| place.row.path == typing.path));
        if self.typing.is_some() {
            self.follow_all()?;
        }
        self.focus = self.focus.and_then(|focus| {
            let layout = &self.page.layout;
            let there = |target: &Target| layout.rect(*target).is_some();
            match focus {
                // The hidden part it was on went to the bar, so it goes to the one before.
                Target::Option(row, option) => {
                    let before = (0..=option).rev().map(|at| Target::Option(row, at));
                    let row = (row..=row).chain([0]).find(|row| {
                        let place = layout.rows.get(*row);
                        place.is_some_and(|place| !place.is_read())
                    });
                    before.chain(row.map(Target::Row)).find(there)
                }
                _ => Some(focus).filter(there),
            }
        });
        // While something is asked, nothing under that can be used.
        let free = self.pointer.filter(|_| self.question.is_none());
        self.hover = free.and_then(|(x, y)| self.hit(x, y));
        self.mark()?;
        self.draw_question()
    }

    fn lay_out(&self) -> Layout {
        lay_out(&self.painter, &self.shown, (self.index, self.picked))
    }

    fn builder(&self) -> Builder<'_> {
        Builder {
            mover: &self.mover,
            painter: &self.painter,
            theme: self.shown.theme(),
            tone: tone(&self.shown.theme(), self.index),
        }
    }

    /// Other widgets are there, so the rows may be others.
    pub fn other_widgets(&mut self) {
        self.stale = true;
    }

    pub fn update(&mut self, shown: Shown) -> Result<()> {
        let mut shown = shown.at(self.shown.place_id());
        shown.keep(&self.shown);
        // What's held stays so. This is asked again as soon as it's let go.
        let done = shown == self.shown && (self.holding || !self.stale);
        if done || self.drag.is_some() {
            return Ok(());
        }
        self.follow_shown(shown)
    }

    fn follow_shown(&mut self, shown: Shown) -> Result<()> {
        let before = std::mem::replace(&mut self.shown, shown);
        self.mover.animate = self.shown.settings.performance.animations != Animations::None;
        let can_join = self.shown.settings.unjoined().is_some();
        let new =
            can_join && before.settings.pairs().is_empty() && self.place_of(Control::Map).is_some();
        self.offers_join = can_join && (self.offers_join || new);
        let looks = |shown: &Shown| {
            let s = &shown.settings;
            let picked = s.theme.picked();
            (
                shown.theme().name,
                [false, true].map(|light| picked.side(light).map(str::to_owned)),
                s.skin,
                s.glass.backdrop,
                s.theme.font_family.clone(),
            )
        };
        // Making everything again takes far longer than a frame, so not with each move over a colour's field.
        self.frame.ground.SetColor(self.shown.ground())?;
        self.stale |= before.settings.theme.colors != self.shown.settings.theme.colors;
        let rows = |s: &Settings| {
            pages()[self.index]
                .groups
                .iter()
                .flat_map(|g| g.rows)
                .map(|row| row.is_shown(s))
                .collect::<Vec<_>>()
        };
        if (self.stale && !self.holding)
            || looks(&before) != looks(&self.shown)
            || (&before.problem, &before.trouble) != (&self.shown.problem, &self.shown.trouble)
        {
            self.stale = false;
            return self.rebuild();
        }
        if rows(&before.settings) != rows(&self.shown.settings)
            || before.hard() != self.shown.hard()
            || (&before.monitors, &before.drives) != (&self.shown.monitors, &self.shown.drives)
            || before.buttons != self.shown.buttons
            || before.hints != self.shown.hints
            || before.settings.hidden() != self.shown.settings.hidden()
            || (&before.update, before.updating) != (&self.shown.update, self.shown.updating)
            || (before.color, before.unfolded) != (self.shown.color, self.shown.unfolded)
            || (&before.fonts, &before.mistakes, &before.import)
                != (&self.shown.fonts, &self.shown.mistakes, &self.shown.import)
            || (before.place, &before.places, before.own())
                != (self.shown.place, &self.shown.places, self.shown.own())
        {
            self.show_map()?;
            return self.refill();
        }
        self.page.layout = self.lay_out();
        self.show_map()?;
        self.follow_all()?;
        // The button that took a key away went with it.
        let gone = |target| self.page.layout.rect(target).is_none();
        if self.hover.is_some_and(gone) {
            self.settle()?;
        }
        self.hint();
        Ok(())
    }

    /// Moves one control to what's set now.
    fn follow(&self, index: usize, widget: &mut Widget) -> Result<()> {
        let (build, mover) = (self.builder(), &self.mover);
        let place = &self.page.layout.rows[index];
        let value = self.shown.value(place.row);
        match widget {
            Widget::Toggle { track, knob } => {
                let on = place.row.control.is_on(&value);
                let (rgb, alpha) = if on {
                    (build.tone, 1.0)
                } else {
                    (build.theme.text, 0.2)
                };
                track.paint(color(rgb, alpha), mover)?;
                knob.paint(
                    color(if on { build.theme.bg } else { build.theme.text }, 1.0),
                    mover,
                )?;
                knob.go(build.px(knob_x(place.control, on)), build.px(KNOB), mover)
            }
            Widget::Slider {
                fill,
                knob,
                number,
                value: before,
            } => {
                let Some(now) = value.as_f64().filter(|now| now != before) else {
                    return Ok(());
                };
                *before = now;
                let x = place.row.control.part(now) as f32 * place.control.width;
                fill.go(build.px(place.control.x), build.px(x.max(8.0)), mover)?;
                knob.go(build.px(place.control.x + x - 7.0), build.px(14.0), mover)?;
                let text = place.row.control.shown_value(now);
                let y = place.control.y + place.control.height / 2.0;
                build.write(
                    number,
                    &text,
                    (TEXT, false),
                    build.theme.text,
                    (place.value_end, y),
                    1.0,
                )
            }
            Widget::Choice {
                bead,
                names: labels,
                current,
            } => {
                let now = chosen(&place.row.control, &value, &self.shown);
                if now == *current {
                    return Ok(());
                }
                let names = names(&place.row.control, &self.shown);
                for (option, rgb) in [(*current, build.theme.text), (now, build.theme.bg)] {
                    let Some(option) = option else { continue };
                    let rect = place.options[option];
                    let at = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
                    build.write(&labels[option], &names[option], (TEXT, true), rgb, at, 0.5)?;
                }
                *current = now;
                if let (Some(bead), Some(now)) = (bead, now) {
                    let rect = place.options[now];
                    bead.go(build.px(rect.x), build.px(rect.width), mover)?;
                }
                Ok(())
            }
            Widget::Themes(ring) => ring.go(
                &build,
                chosen(&place.row.control, &value, &self.shown),
                place,
            ),
            Widget::Layouts {
                pictures,
                ring,
                look,
            } => {
                let now = self.shown.look();
                if now != *look {
                    *look = now;
                    for ((visual, tile), way) in pictures.iter().zip(&place.options).zip(Way::ALL) {
                        build.layout(visual, *tile, *way, look)?;
                    }
                }
                ring.go(
                    &build,
                    chosen(&place.row.control, &value, &self.shown),
                    place,
                )
            }
            Widget::Key {
                groove,
                name,
                text,
                caret,
                cross,
                line,
                look: before,
            } => {
                let path = place.row.path;
                let recording = self.recording.as_ref().filter(|r| r.row == index);
                let typing = self.typing.as_ref().filter(|typing| typing.path == path);
                let typing = typing.map(|typing| &typing.field);
                let look = KeyLook::of_row(place.row, &self.shown, typing, recording);
                let Some(look) = look else {
                    return Ok(());
                };
                if look == *before {
                    return Ok(());
                }
                write_key(&build, place, &look, (text, caret, line))?;
                groove.paint(groove_color(&build, look.recording), mover)?;
                let ease = |visual: &SpriteVisual, property, to| {
                    mover.ease(&visual.cast()?, property, to, 0.15)
                };
                let shown = |on| if on { 1.0 } else { 0.0 };
                ease(cross, OPACITY, shown(look.set && !look.recording))?;
                ease(line, OPACITY, shown(look.line.is_some()))?;
                let y = key_name_y(&build, place, name.Size()?.Y, look.line.is_some());
                ease(name, h!("Offset.Y"), y)?;
                *before = look;
                Ok(())
            }
            Widget::Field { mark } => build.move_mark(mark, place, &self.shown),
            Widget::Button | Widget::Map | Widget::Hidden(_) => Ok(()),
        }
    }

    /// Moves every control to what's set now.
    fn follow_all(&mut self) -> Result<()> {
        let mut widgets = std::mem::take(&mut self.page.widgets);
        let result = widgets
            .iter_mut()
            .enumerate()
            .try_for_each(|(index, widget)| self.follow(index, widget));
        self.page.widgets = widgets;
        self.compose()?;
        result
    }

    /// Tells Windows where the caret of what's typed is, for scripts that are written in several steps.
    fn compose(&self) -> Result<()> {
        let Some(Typing { path, field }) = &self.typing else {
            return Ok(());
        };
        let mut rows = self.page.layout.rows.iter();
        if let Some(place) = rows.find(|place| place.row.path == *path) {
            let line = typed(&self.painter, &field.text, (field.caret, field.anchor))?;
            let (rect, px) = (place.control, |length| self.painter.px(length));
            let y = rect.y + HEADER - self.scroll() + rect.height / 2.0 - 9.0;
            compose_at(
                self.window,
                (px(rect.x + FIELD) + line.caret, px(y)),
                px(18.0),
            );
        }
        Ok(())
    }

    /// The row and the setting of a key or a line of text, if that's what this is.
    fn key_at(&self, target: Option<Target>) -> Option<(usize, &'static str)> {
        let (Target::Row(row) | Target::Option(row, _)) = target? else {
            return None;
        };
        let place = self.page.layout.rows.get(row)?;
        let usable = place.row.control.is_field() && self.shown.why_not(place.row.path).is_none();
        usable.then_some((row, place.row.path))
    }

    /// Whether the next keys are for a setting, so nothing else should do anything with them.
    pub fn recording(&self) -> bool {
        self.recording.is_some()
    }

    /// Starts typing in a line of text, with the caret where it was clicked.
    fn start_typing(&mut self, row: usize, x: Option<f32>) -> Result<()> {
        let place = &self.page.layout.rows[row];
        let (path, left) = (place.row.path, place.control.x + FIELD);
        if self.typing.as_ref().map(|typing| typing.path) != Some(path) {
            let text = text_of(&self.shown.read(path));
            let field = Field::new(&text);
            self.typing = Some(Typing { path, field });
        }
        if let (Some(typing), Some(x)) = (&mut self.typing, x) {
            let painter = &self.painter;
            let field = &mut typing.field;
            let line = typed(painter, &field.text, (field.caret, field.anchor))?;
            let letter = line.letter_at(painter.px(x - left))?;
            field.place(letter, held(VK_SHIFT));
        }
        self.follow_all()
    }

    /// Takes over what was typed, unless it's what's set already.
    fn finish_typing(&mut self) -> Result<Option<Ask>> {
        let Some(Typing { path, field }) = self.typing.take() else {
            return Ok(None);
        };
        self.follow_all()?;
        let text = field.text.trim();
        let same = self.shown.read(path) == text;
        Ok((!same).then(|| Ask::Set(path, json!(text))))
    }

    /// A key while something is typed. Letters come by themselves.
    fn type_key(&mut self, combo: Combo) -> Result<Option<Ask>> {
        let Some(typing) = &mut self.typing else {
            return Ok(None);
        };
        match field::key(combo) {
            Some(field::Key::Enter) => return self.finish_typing(),
            Some(field::Key::Escape) => self.typing = None,
            Some(field::Key::Tab) => {
                let ask = self.finish_typing()?;
                self.key(combo)?;
                return Ok(ask);
            }
            Some(field::Key::Paste) => {
                if let Some(text) = clipboard::text(self.window) {
                    typing.field.insert(text.trim());
                }
            }
            Some(does @ (field::Key::Copy | field::Key::Cut)) => {
                let selected = typing.field.selected();
                if !selected.is_empty()
                    && clipboard::put(self.window, selected)
                    && does == field::Key::Cut
                {
                    typing.field.remove();
                }
            }
            Some(field::Key::All) => typing.field.select_all(),
            Some(field::Key::Edit(edit, extends)) => typing.field.go(edit, extends),
            None => return Ok(None),
        }
        self.follow_all()?;
        Ok(None)
    }

    fn listen(&mut self, row: Option<usize>) -> Result<()> {
        if let Some(at) =
            row.filter(|at| matches!(self.page.layout.rows[*at].row.control, Control::Text(_)))
        {
            return self.start_typing(at, None);
        }
        self.recording = row.map(|row| Recording {
            row,
            held: Combo::default(),
            refused: None,
        });
        self.follow_all()
    }

    /// Takes a key for the setting that's being recorded.
    fn record(&mut self, combo: Combo) -> Result<Option<Ask>> {
        let Some(recording) = &mut self.recording else {
            return Ok(None);
        };
        let path = self.page.layout.rows[recording.row].row.path;
        let value = match record(combo) {
            Recorded::Held(held) => {
                recording.held = held;
                if held != Combo::default() {
                    recording.refused = None;
                }
                self.follow_all()?;
                return Ok(None);
            }
            Recorded::No(why) => {
                recording.refused = Some(why);
                self.follow_all()?;
                return Ok(None);
            }
            Recorded::Done(combo) => combo.to_string(),
            Recorded::Clear => String::new(),
            Recorded::Cancel => {
                self.listen(None)?;
                return Ok(None);
            }
            Recorded::Leave => {
                self.listen(None)?;
                return self.key(combo);
            }
        };
        self.listen(None)?;
        Ok(Some(Ask::Set(path, json!(value))))
    }

    fn scroll_to(&mut self, to: f32) -> Result<()> {
        let to = to.clamp(0.0, self.page.layout.reach(self.tall));
        let scale = self.painter.scale;
        self.page.scroll.go((-to * scale).round(), &self.mover)?;
        if let Some(thumb) = &self.page.thumb {
            let y = self.painter.px(thumb_y(&self.page.layout, to, self.tall));
            self.mover
                .ease(&thumb.visual.cast()?, h!("Offset.Y"), y, 0.2)?;
        }
        Ok(())
    }

    fn scroll(&self) -> f32 {
        -self.page.scroll.target() / self.painter.scale
    }

    /// Moves another page in, from the side its tab is on.
    /// Shows the page of this name.
    pub fn to_top(&mut self) -> Result<()> {
        self.scroll_to(0.0)
    }

    pub fn turn_to(&mut self, id: &str) -> Result<()> {
        match form::pages().iter().position(|page| page.id == id) {
            Some(index) => self.show_page(index),
            None => Ok(()),
        }
    }

    fn show_page(&mut self, index: usize) -> Result<()> {
        self.keep()?;
        if index == self.index {
            return Ok(());
        }
        let side = self
            .painter
            .px(if index > self.index { 28.0 } else { -28.0 });
        self.index = index;
        self.focus = self.focus.map(|_| Target::Page(index));
        for (from, visual) in self.glow.take().into_iter().chain(self.ring.take()) {
            self.leaving.add(&from, visual.cast()?, &self.mover)?;
        }
        let page = build(
            &self.builder(),
            &self.shown,
            self.lay_out(),
            self.picked,
            0.0,
            self.tall,
        )?;
        let old = std::mem::replace(&mut self.page, page);
        self.page.root.SetOpacity(0.0)?;
        self.page.root.SetOffset(Vector3 {
            X: side,
            Y: 0.0,
            Z: 0.0,
        })?;
        self.frame.pages.Children()?.InsertAtTop(&self.page.root)?;
        self.mover
            .ease_after(OUT / 2.0, &self.page.root.cast()?, OPACITY, 1.0, 0.2)?;
        self.mover.ease(&self.page.root.cast()?, X, 0.0, 0.32)?;
        self.mover.ease(&old.root.cast()?, X, -side / 2.0, OUT)?;
        self.leaving
            .add_in(OUT, &self.frame.pages, old.root.cast()?, &self.mover)?;
        let build = Builder {
            mover: &self.mover,
            painter: &self.painter,
            theme: self.shown.theme(),
            tone: tone(&self.shown.theme(), index),
        };
        self.frame.show(&build, &self.page.layout, index)?;
        self.settle()
    }

    fn slider(&self, target: Option<Target>) -> Option<&Round> {
        let target = target.filter(|target| !self.is_greyed(*target));
        let Some(Target::Row(row)) = target else {
            return None;
        };
        match self.page.widgets.get(row) {
            Some(Widget::Slider { knob, .. }) => Some(knob),
            _ => None,
        }
    }

    /// Lights up what's under the pointer, and rings what the keyboard is on.
    fn mark(&mut self) -> Result<()> {
        for (from, visual) in self.glow.take().into_iter().chain(self.ring.take()) {
            self.leaving.add(&from, visual.cast()?, &self.mover)?;
        }
        for (index, _) in self.page.widgets.iter().enumerate() {
            let target = Some(Target::Row(index));
            if let Some(knob) = self.slider(target) {
                knob.swell(
                    if self.hover == target || self.pressed == target {
                        1.4
                    } else {
                        1.0
                    },
                    self.painter.px(14.0),
                    &self.mover,
                )?;
            }
        }
        let into = |target: &Target| match target {
            Target::Close | Target::Page(_) => self.frame.header.clone(),
            _ => self.page.scroller.clone(),
        };
        let radius = |target: Target| match target {
            Target::Page(_) => 12.0,
            Target::Close => 99.0,
            Target::Option(row, _)
                if self.page.layout.rows[row].row.control == Control::Map
                    && !matches!(self.on_the_map(Some(target)), Some((Held::Part(_), _))) =>
            {
                13.0
            }
            Target::Row(row) | Target::Option(row, _) => {
                match self.page.layout.rows[row].row.control {
                    Control::Map => 99.0,
                    Control::Themes | Control::Layouts => 12.0,
                    Control::Field | Control::Hidden => 10.0,
                    control if control.is_switch() => 12.0,
                    _ => 9.0,
                }
            }
        };
        let build = self.builder();
        let hover = self
            .hover
            .filter(|hover| self.slider(Some(*hover)).is_none() && self.drag.is_none())
            .filter(|hover| !self.is_greyed(*hover))
            .filter(|hover| !matches!(hover, Target::Option(row, _) if self.page.layout.rows[*row].row.control == Control::Field));
        // A part on the map lights up as the circle it is.
        let lit = |target: Target| {
            let rect = self.page.layout.rect(target)?;
            let Some((Held::Part(_), _)) = self.on_the_map(Some(target)) else {
                return Some(rect);
            };
            let Target::Option(row, _) = target else {
                return Some(rect);
            };
            let inset = quartz_core::panel::inset(&self.page.layout.rows[row].options);
            Some(Rect::new(
                rect.x + inset,
                rect.y + inset,
                rect.width - 2.0 * inset,
                rect.height - 2.0 * inset,
            ))
        };
        let glow = match hover.zip(hover.and_then(lit)) {
            Some((target, rect)) => {
                let into = into(&target);
                // A whole row is a lot to light up.
                let alpha = if rect.width > 400.0 { 0.05 } else { 0.1 };
                let round = build.round(&into, rect, radius(target), build.theme.text, alpha)?;
                round.visual.SetOpacity(0.0)?;
                self.mover.ease(&round.visual.cast()?, OPACITY, 1.0, 0.12)?;
                Some((into, round.visual))
            }
            None => None,
        };
        let ring = match self
            .focus
            .zip(self.focus.and_then(|target| self.page.layout.rect(target)))
        {
            Some((target, rect)) => {
                let into = into(&target);
                let radius = if matches!(target, Target::Row(row) if self.page.layout.rows[row].row.control == Control::Map)
                {
                    18.0
                } else {
                    radius(target).max(12.0)
                };
                let out = if rect.width > 400.0 { 0.0 } else { 3.0 };
                Some((
                    into.clone(),
                    build.outline(&into, rect, out, radius, build.theme.text)?,
                ))
            }
            None => None,
        };
        (self.glow, self.ring) = (glow, ring);
        self.hint();
        Ok(())
    }

    /// The setting an option stands for, or a slider with the pointer at `x`.
    fn ask(&self, target: Target, x: Option<f32>) -> Option<Ask> {
        let place = |row: usize| self.page.layout.rows.get(row);
        match target {
            Target::Close => Some(Ask::Close),
            Target::Page(_) => None,
            Target::Option(row, option) => {
                let row = place(row)?.row;
                if row.control.is_field() {
                    // Recording is something it does by itself.
                    return (option == 1).then(|| Ask::Set(row.path, json!("")));
                }
                let (value, _) = offers(&row.control, &self.shown).into_iter().nth(option)?;
                Some(Ask::Set(row.path, form::chosen(&value)))
            }
            Target::Row(row) => {
                let place = place(row)?;
                let path = place.row.path;
                match place.row.control {
                    control if control.is_switch() => {
                        let now = self.shown.value(place.row);
                        Some(Ask::Set(path, control.switched(&now, !control.is_on(&now))))
                    }
                    Control::Button(action, _) => Some(Ask::Do(action)),
                    Control::Fonts => Some(Ask::Set(path, json!(looks::LIST))),
                    Control::Colors => {
                        let picked = self.shown.color.unwrap_or(0);
                        Some(Ask::Set(
                            path,
                            json!(quartz_core::colors::NAMES[picked].name),
                        ))
                    }
                    Control::Number { .. } => {
                        let part = f64::from((x? - place.control.x) / place.control.width);
                        self.ask_number(row, place.row.control.at_part(part))
                    }
                    _ => None,
                }
            }
        }
    }

    fn ask_number(&self, row: usize, value: f64) -> Option<Ask> {
        let row = self.page.layout.rows.get(row)?.row;
        let value = row.control.snap(value);
        let now = self.shown.value(row).as_f64()?;
        ((value - now).abs() > 1e-5).then(|| Ask::Set(row.path, json!(value)))
    }

    /// Steps through options, or along a slider.
    fn nudge(&self, by: i32) -> Option<Ask> {
        let Some(Target::Row(index)) = self.focus else {
            return None;
        };
        let row = self.page.layout.rows.get(index)?.row;
        let value = self.shown.value(row);
        match row.control {
            Control::Number { step, .. } => {
                self.ask_number(index, value.as_f64()? + f64::from(by) * step)
            }
            control if control.is_switch() => (control.is_on(&value) != (by > 0))
                .then(|| Ask::Set(row.path, control.switched(&value, by > 0))),
            Control::Button(..)
            | Control::Map
            | Control::Hidden
            | Control::Key
            | Control::Text(_)
            | Control::Field
            | Control::Lines(_) => None,
            Control::Fonts if !self.shown.unfolded => None,
            _ => {
                // The first is the button that unfolds the fonts.
                let least = i32::from(row.control == Control::Fonts);
                let count = offers(&row.control, &self.shown).len() as i32;
                let now = chosen(&row.control, &value, &self.shown).map_or(-1, |now| now as i32);
                let next = (now + by).clamp(least, count - 1);
                if next == now {
                    None
                } else {
                    self.ask(Target::Option(index, next as usize), None)
                }
            }
        }
    }

    /// Whether each move of the pointer changes a setting.
    pub fn is_changing(&self) -> bool {
        self.holding || self.slider(self.pressed).is_some()
    }

    /// Follows the pointer if nothing but what's held has to, and says whether that's so. Else it's for `input`.
    pub fn follow_pointer(&mut self, x: i32, y: i32) -> Result<bool> {
        let scale = self.painter.scale;
        let (x, y) = (x as f32 / scale, y as f32 / scale);
        if self.question.is_some() || self.is_changing() {
            return Ok(false);
        }
        if self.drag.is_some() {
            if self.hover.is_some() {
                return Ok(false);
            }
            self.pointer = Some((x, y));
            self.drag_to((x, y))?;
            return Ok(true);
        }
        let same = self.pointer.is_some() && self.hit(x, y) == self.hover;
        if same {
            self.pointer = Some((x, y));
        }
        Ok(same)
    }

    pub fn input(&mut self, input: Input) -> Result<Option<Ask>> {
        if let Some(done) = self.while_asked(&input)? {
            return Ok(done);
        }
        let ask = match self.take(input)? {
            Some(Ask::Set(path, _)) if self.shown.why_not(path).is_some() => None,
            Some(ask) => self.placed(ask)?,
            None => None,
        };
        self.question_first(ask)
    }

    fn take(&mut self, input: Input) -> Result<Option<Ask>> {
        let scale = self.painter.scale;
        let at = |x: i32, y: i32| (x as f32 / scale, y as f32 / scale);
        let slider = |panel: &Self, target| panel.slider(target).is_some();
        match input {
            Input::Move(x, y) => {
                let (x, y) = at(x, y);
                self.pointer = Some((x, y));
                if self.drag.is_some() {
                    self.drag_to((x, y))?;
                    return Ok(None);
                }
                if slider(self, self.pressed) {
                    return Ok(self.pressed.and_then(|target| self.ask(target, Some(x))));
                }
                if self.holding {
                    return Ok(self.ask_field(x, y));
                }
                let hover = self.hit(x, y);
                if hover != self.hover {
                    self.hover = hover;
                    self.mark()?;
                }
            }
            Input::Leave => {
                self.pointer = None;
                if self.hover.take().is_some() {
                    self.mark()?;
                }
            }
            Input::Down(x, y) => {
                let (x, y) = at(x, y);
                self.pointer = Some((x, y));
                self.offers_join = false;
                self.pressed = self.hit(x, y);
                self.grab((x, y));
                if self.focus.take().is_some() {
                    self.mark()?;
                }
                // A click anywhere else is done with it.
                let here = self.key_at(self.pressed).map(|(row, _)| row);
                if self.recording.as_ref().is_some_and(|r| Some(r.row) != here) {
                    self.listen(None)?;
                }
                let typing = self.typing.as_ref().map(|typing| typing.path);
                if typing.is_some() && typing != self.key_at(self.pressed).map(|(_, path)| path) {
                    return self.finish_typing();
                }
                self.holding = self.picks_colour(self.pressed);
                if slider(self, self.pressed) {
                    return Ok(self.pressed.and_then(|target| self.ask(target, Some(x))));
                }
                if self.holding {
                    return Ok(self.ask_field(x, y));
                }
            }
            Input::Up(x, y) => {
                let (x, y) = at(x, y);
                let hit = self.hit(x, y);
                let pressed = self.pressed.take();
                let held = std::mem::take(&mut self.holding);
                if held && !slider(self, pressed) {
                    return Ok(None);
                }
                if let Some(drag) = self.drag.take() {
                    return self.drop_held(drag, hit, pressed);
                }
                if slider(self, pressed) {
                    // Its knob goes back to its size.
                    self.mark()?;
                }
                if slider(self, pressed) || hit != pressed {
                    return Ok(None);
                }
                if let Some(Target::Page(index)) = hit {
                    self.show_page(index)?;
                }
                if let (Some((row, _)), Some(Target::Option(_, 0))) = (self.key_at(hit), hit) {
                    if let Control::Text(_) = self.page.layout.rows[row].row.control {
                        self.start_typing(row, Some(x))?;
                        return Ok(None);
                    }
                    let again = self.recording.is_some();
                    self.listen((!again).then_some(row))?;
                }
                return Ok(hit.and_then(|target| self.ask(target, None)));
            }
            Input::Right(x, y) if self.pressed.is_none() => {
                let (x, y) = at(x, y);
                self.offers_join = false;
                let on = self.on_the_map(self.hit(x, y));
                if let Some((Held::Part(item), _)) = on
                    && let Some(pair) = self.shown.settings.pair_of(item)
                {
                    return Ok(Some(Ask::Set(pair.path, json!(!pair.on))));
                }
            }
            Input::Right(..) => {}
            Input::Lost => {
                (self.pressed, self.holding) = (None, false);
                if self.drag.take().is_some() {
                    self.show_map()?;
                }
            }
            Input::Wheel(delta) => {
                self.scroll_to(self.scroll() - delta as f32 * 0.75)?;
                self.hover = self.pointer.and_then(|(x, y)| self.hit(x, y));
                self.mark()?;
            }
            Input::Close => return Ok(Some(Ask::Close)),
            Input::Wish(id, wish) => return self.wish(&id, wish),
            Input::Scale(scale, rect) => {
                self.rescale(scale, (rect.bottom - rect.top) as f32 / scale)?;
            }
            Input::Key(combo) if self.typing.is_some() => return self.type_key(combo),
            Input::Letter(letter) => {
                if let Some(typing) = &mut self.typing {
                    typing.field.insert(letter.encode_utf8(&mut [0; 4]));
                    self.follow_all()?;
                }
            }
            Input::Key(combo) if self.recording() => return self.record(combo),
            Input::Key(combo) => return self.key(combo),
            Input::KeyUp(held) if self.recording() => return self.record(Combo { key: 0, ..held }),
            Input::KeyUp(_) => {}
            // Or the keys would go on being ours to record, and do nothing.
            Input::Blur => {
                self.tip = None;
                if self.recording() {
                    self.listen(None)?;
                }
            }
        }
        Ok(None)
    }

    fn rescale(&mut self, scale: f32, tall: f32) -> Result<()> {
        // The scroll is kept in screen pixels.
        let scroll = self.scroll();
        (self.painter.scale, self.tall) = (scale, tall);
        self.page
            .scroll
            .jump((-scroll * scale).round(), &self.mover)?;
        self.pointer = None;
        self.rebuild()
    }

    fn key(&mut self, combo: Combo) -> Result<Option<Ask>> {
        let Combo { shift, ctrl, .. } = combo;
        let key = VIRTUAL_KEY(combo.key);
        if let Some(done) = self.map_key(key, combo) {
            return done;
        }
        let page = |by: usize| (self.index + by) % pages().len();
        match key {
            VK_ESCAPE => return Ok(Some(Ask::Close)),
            VK_Z if ctrl => return Ok(Some(Ask::Do(Action::Undo))),
            VK_TAB if ctrl => self.show_page(page(if shift { pages().len() - 1 } else { 1 }))?,
            VK_TAB => {
                let mut next = self.page.layout.step(self.focus, self.index, shift);
                if let Target::Row(row) = next
                    && self.page.layout.rows[row].row.control == Control::Hidden
                {
                    let hidden = self.shown.settings.in_the_box();
                    let at = hidden.iter().position(|item| *item == self.picked);
                    next = Target::Option(row, at.unwrap_or(0));
                }
                self.focus = Some(next);
                if let (Target::Row(_) | Target::Option(..), Some(rect)) =
                    (next, self.page.layout.rect(next))
                {
                    self.scroll_to(self.page.layout.reveal(rect, self.scroll(), self.tall))?;
                }
                self.mark()?;
            }
            VK_PRIOR => self.scroll_to(self.scroll() - (self.tall - HEADER) * 0.8)?,
            VK_NEXT => self.scroll_to(self.scroll() + (self.tall - HEADER) * 0.8)?,
            VK_SPACE | VK_RETURN if self.key_at(self.focus).is_some() => {
                self.listen(self.key_at(self.focus).map(|(row, _)| row))?;
            }
            VK_BACK | VK_DELETE => {
                let set = |path: &&str| self.shown.read(path) != "";
                let key = self.key_at(self.focus).filter(|(_, path)| set(path));
                return Ok(key.map(|(_, path)| Ask::Set(path, json!(""))));
            }
            VK_SPACE | VK_RETURN => return Ok(self.focus.and_then(|focus| self.ask(focus, None))),
            VK_LEFT | VK_RIGHT if matches!(self.focus, Some(Target::Page(_))) => {
                self.show_page(page(if key == VK_LEFT { pages().len() - 1 } else { 1 }))?;
            }
            VK_LEFT | VK_RIGHT if self.on_field() => {
                return Ok(self.field_key((if key == VK_LEFT { -1 } else { 1 }, 0)));
            }
            VK_UP | VK_DOWN if self.on_field() => {
                return Ok(self.field_key((0, if key == VK_UP { 1 } else { -1 })));
            }
            VK_LEFT => return Ok(self.nudge(-1)),
            VK_RIGHT => return Ok(self.nudge(1)),
            VK_UP | VK_DOWN => {
                let sign = if key == VK_UP { -1 } else { 1 };
                let control = match self.focus {
                    Some(Target::Row(row)) => self
                        .page
                        .layout
                        .rows
                        .get(row)
                        .map(|place| place.row.control),
                    _ => None,
                };
                match control {
                    Some(control) if tiles(&control).is_some() => {
                        let columns = tiles(&control).map_or(1, |(columns, ..)| columns);
                        return Ok(self.nudge(sign * columns as i32));
                    }
                    Some(Control::Number { .. }) => {
                        return Ok(self.nudge(-sign));
                    }
                    _ => self.scroll_to(self.scroll() + sign as f32 * 60.0)?,
                }
            }
            _ => {}
        }
        Ok(None)
    }

    pub fn scale(&self) -> f32 {
        self.painter.scale
    }

    /// The parts of the header with something to click, from left to right. The rest moves the window.
    pub fn header_taken(&self) -> [(f32, f32); 2] {
        let Layout { dock, close, .. } = &self.page.layout;
        [(dock.x, dock.end()), (close.x, close.end())]
    }

    pub fn leaving(&self) -> usize {
        let map = self.page.map.as_ref();
        self.leaving.len() + map.map_or(0, |map| map.leaving.len())
    }

    pub fn clean(&mut self) {
        let now = self.mover.now();
        self.leaving.clean(now);
        if let Some(map) = &mut self.page.map {
            map.leaving.clean(now);
        }
    }

    /// What's on it and where, from the top left of the window in screen pixels.
    pub fn report(&self) -> Value {
        let scale = self.painter.scale;
        let scroll = self.scroll();
        let rect = |r: Rect, page: bool| {
            let y = if page { r.y + HEADER - scroll } else { r.y };
            json!([
                (r.x * scale) as i32,
                (y * scale) as i32,
                (r.width * scale) as i32,
                (r.height * scale) as i32
            ])
        };
        let mut places = serde_json::Map::new();
        for (tab, page) in self.page.layout.tabs.iter().zip(pages()) {
            places.insert(format!("page {}", page.id), rect(*tab, false));
        }
        places.insert("close".into(), rect(self.page.layout.close, false));
        for (name, button) in self.question_places() {
            places.insert(name.into(), rect(button, false));
        }
        for place in &self.page.layout.rows {
            let name = if place.row.path.is_empty() {
                place.row.label
            } else {
                place.row.path
            };
            // The first of two buttons of the same name keeps it.
            places
                .entry(name)
                .or_insert_with(|| rect(place.control, true));
            for ((value, _), option) in offers(&place.row.control, &self.shown)
                .iter()
                .zip(&place.options)
            {
                places.insert(format!("{name}={value}"), rect(*option, true));
            }
        }
        let recording = self
            .recording
            .as_ref()
            .map(|r| self.page.layout.rows[r.row].row.path);
        let keys: serde_json::Map<_, _> = self
            .page
            .widgets
            .iter()
            .zip(&self.page.layout.rows)
            .filter_map(|(widget, place)| match widget {
                Widget::Key { look, .. } => Some((
                    place.row.path.to_owned(),
                    json!({"text": look.text, "caret": look.caret.map(|(at, _)| at), "line": look.line.as_ref().map(|(line, _)| line)}),
                )),
                _ => None,
            })
            .collect();
        let build = self.builder();
        let rows = self.page.widgets.iter().zip(&self.page.layout.rows);
        let drawn: serde_json::Map<_, _> = rows
            .filter_map(|(widget, place)| match widget {
                Widget::Themes(ring) | Widget::Layouts { ring, .. } => {
                    let around = ring.around(&build, place);
                    let mut offered = offers(&place.row.control, &self.shown);
                    let name = around.map(|at| offered.swap_remove(at).0);
                    Some((place.row.path.to_owned(), json!(name)))
                }
                Widget::Choice { current, .. } => {
                    let mut offered = offers(&place.row.control, &self.shown);
                    let name = current.map(|at| offered.swap_remove(at).0);
                    Some((place.row.path.to_owned(), json!(name)))
                }
                _ => None,
            })
            .collect();
        let map = self.page.map.as_ref();
        let bar = map.map(|map| {
            map.parts()
                .into_iter()
                .map(|(item, _)| item)
                .collect::<Vec<_>>()
        });
        let tip = self.tip.as_ref().and_then(|(_, tip)| tip.as_ref());
        let greyed = self.shown.hints.iter().filter(|hint| hint.off);
        let greyed: Vec<_> = greyed.map(|hint| hint.path).collect();
        json!({"window": self.window.0 as isize, "drawn": drawn, "bar": bar, "groups": map.map(Map::groups), "pill": map.and_then(Map::pill), "tip": tip.map(|tip| &tip.text), "greyed": greyed, "hard": self.shown.hard(), "question": self.question_text(), "recording": recording, "keys": keys, "page": pages()[self.index].id, "picked": self.picked, "place": self.shown.place_id(), "dragging": self.drag.as_ref().is_some_and(|drag| drag.over.is_some()), "problem": self.shown.problem, "scroll": scroll, "places": places})
    }
}

/// How long rows take to make way for others, which come in halfway through.
const OUT: f64 = 0.09;

const KNOB: f32 = 20.0;

fn knob_x(track: Rect, on: bool) -> f32 {
    if on {
        track.end() - INSET - KNOB
    } else {
        track.x + INSET
    }
}

/// The line in the middle, or above what's written under it.
fn key_name_y(build: &Builder, place: &RowPlace, height: f32, above: bool) -> f32 {
    let y = place.label.map_or(0.0, |(_, y)| y) - if above { 8.0 } else { 0.0 };
    (y * build.painter.scale - height / 2.0).round()
}

fn groove_color(build: &Builder, recording: bool) -> windows::UI::Color {
    if recording {
        color(build.tone, 0.3)
    } else {
        color(build.theme.text, 0.09)
    }
}

/// Between the edge of a line of text and its first letter.
const FIELD: f32 = 12.0;

/// A line while it's typed in.
fn typed(painter: &Painter, text: &str, at: (usize, usize)) -> Result<Line> {
    let room = painter.px(KEY - 2.0 * FIELD);
    Line::new(painter, text, (TEXT, true), Some(at), (room, 0.0))
}

/// Writes the texts of a key's control, or of a line of text.
fn write_key(
    build: &Builder,
    place: &RowPlace,
    look: &KeyLook,
    (text, caret, line): (&SpriteVisual, &SpriteVisual, &SpriteVisual),
) -> Result<()> {
    let theme = build.theme;
    let quiet = theme.bg.mix(theme.text, 0.68);
    let rect = place.control;
    let cross = if look.set { KEY_CLEAR + INSET } else { 0.0 };
    let room = KEY - cross - if look.line_of_text { 2.0 * FIELD } else { 16.0 };
    let middle = rect.y + rect.height / 2.0;
    let rgb = if look.set || look.recording {
        theme.text
    } else {
        quiet
    };
    let mut along = 0.0;
    if let Some(at) = look.caret {
        let painter = &build.painter;
        let line = typed(painter, &look.text, at)?;
        let size = (painter.px(KEY - 2.0 * FIELD), painter.px(rect.height));
        text.SetBrush(&line.paint(painter, size, rgb, build.tone)?)?;
        text.SetSize(Vector2 {
            X: size.0,
            Y: size.1,
        })?;
        text.SetOffset(Vector3 {
            X: build.px(rect.x + FIELD),
            Y: build.px(rect.y),
            Z: 0.0,
        })?;
        along = line.caret;
    } else {
        let words = build.fit(&look.text, (TEXT, true), room)?;
        let (at, align) = if look.line_of_text {
            ((rect.x + FIELD, middle), 0.0)
        } else {
            ((rect.x + (KEY - cross) / 2.0, middle), 0.5)
        };
        build.write(text, &words, (TEXT, true), rgb, at, align)?;
    }
    caret.SetIsVisible(look.caret.is_some())?;
    caret.SetOffset(Vector3 {
        X: build.px(rect.x + FIELD) + along,
        Y: build.px(middle - 9.0),
        Z: 0.0,
    })?;
    if let (Some((words, wrong)), Some((x, y))) = (&look.line, place.label) {
        let rgb = if *wrong {
            // As much of the warning as can still be read on any of the themes.
            theme.cpu_high_usage.mix(theme.text, 0.35)
        } else {
            quiet
        };
        let words = build.fit(words, (SMALL, false), rect.x - x - 12.0)?;
        build.write(line, &words, (SMALL, false), rgb, (x, y + 10.0), 0.0)?;
    }
    Ok(())
}

fn thumb_size(layout: &Layout, tall: f32) -> f32 {
    let view = tall - HEADER;
    ((view - 16.0) * view / layout.height).max(30.0)
}

fn thumb_y(layout: &Layout, scroll: f32, tall: f32) -> f32 {
    let room = tall - HEADER - 16.0 - thumb_size(layout, tall);
    HEADER + 4.0 + room * scroll / layout.reach(tall).max(1.0)
}

/// Each page has a colour of its own, as in neosoft.
fn tone(theme: &Theme, page: usize) -> Rgb {
    [
        theme.accent,
        theme.ws[1],
        theme.ws[2],
        theme.ws[3],
        theme.ws[4],
        theme.ws[0],
    ][page % 6]
}

fn chosen(control: &Control, value: &Value, shown: &Shown) -> Option<usize> {
    let value = text_of(value);
    offers(control, shown)
        .iter()
        .position(|(option, _)| option.eq_ignore_ascii_case(&value))
}

fn lay_out(painter: &Painter, shown: &Shown, (index, picked): (usize, Item)) -> Layout {
    let measure = |text: &str, size: f32, bold: bool| {
        painter
            .text(text, size, bold)
            .map_or(0.0, |text| text.width / painter.scale)
    };
    let mut all = layout(index, picked, &shown.settings, &measure, &|control| {
        names(control, shown)
    });
    if shown.hard() {
        make_room(&mut all);
    }
    all
}

/// How much room what's said under the Tint takes.
const SAID: f32 = 40.0;

/// Moves all that's under the Tint down, for something to be said there.
fn make_room(all: &mut Layout) {
    let Some(tint) = all
        .rows
        .iter()
        .position(|place| place.row.path == "glass.tint")
    else {
        return;
    };
    let under = all.rows[tint].whole.bottom();
    let down = |rect: &mut Rect| {
        if rect.y >= under - 0.5 {
            rect.y += SAID;
        }
    };
    for (number, place) in all.rows.iter_mut().enumerate() {
        if number <= tint {
            continue;
        }
        down(&mut place.whole);
        down(&mut place.control);
        place.options.iter_mut().for_each(down);
        for at in [&mut place.label, &mut place.note].into_iter().flatten() {
            at.1 += SAID;
        }
    }
    for well in &mut all.wells {
        if well.y < under && well.bottom() >= under - 0.5 {
            well.height += SAID;
        } else {
            down(well);
        }
    }
    for title in all.titles.iter_mut().filter(|title| title.2 >= under - 0.5) {
        title.2 += SAID;
    }
    all.height += SAID;
}

/// A bubble under the Tint that says to raise it, with an arrow up at it. It's solid, to be read over anything.
fn say_tint(build: &Builder, body: &ContainerVisual, place: &RowPlace) -> Result<()> {
    const TEXT_HERE: &str = "Hard to read over this? Raise the Tint.";
    const ARROW: f32 = 7.0;
    let theme = build.theme;
    let wide = build.width(TEXT_HERE, TEXT, true) + 28.0;
    let under = place.whole.bottom();
    let middle = place.control.x + place.control.width / 2.0;
    // Under the middle of the slider, unless that would leave the card.
    let x = (middle - wide / 2.0)
        .min(place.whole.end() - wide)
        .max(place.control.x);
    let bubble = Rect::new(x, under + ARROW, wide, SAID - ARROW - 7.0);
    build.arrow(body, (middle, under), ARROW + 1.0, theme.warning())?;
    build.round(body, bubble, 10.0, theme.warning(), 1.0)?;
    let at = (x + wide / 2.0, bubble.y + bubble.height / 2.0);
    build.text(body, TEXT_HERE, (TEXT, true), theme.bg, at, 0.5)?;
    Ok(())
}

impl Frame {
    /// Moves the tabs and the bead to the page.
    fn show(&mut self, build: &Builder, layout: &Layout, index: usize) -> Result<()> {
        let mover = build.mover;
        for (number, tab) in self.tabs.iter_mut().enumerate() {
            tab.x.go(build.px(layout.icons[number]), mover)?;
            let on = number == index;
            for (visual, on) in [(&tab.icons[0], !on), (&tab.icons[1], on), (&tab.name, on)] {
                mover.ease(&visual.cast()?, OPACITY, if on { 1.0 } else { 0.0 }, 0.16)?;
            }
        }
        self.bead.paint(color(build.tone, 1.0), mover)?;
        self.bead.go(
            build.px(layout.tabs[index].x),
            build.px(layout.tabs[index].width),
            mover,
        )
    }
}

/// The whole window: the frame, with one page in it.
fn open(
    mover: &Mover,
    painter: &Painter,
    shown: &Shown,
    at: (usize, Item),
    scroll: f32,
    tall: f32,
) -> Result<(Frame, Page)> {
    let theme = shown.theme();
    let build = Builder {
        mover,
        painter,
        theme,
        tone: tone(&theme, at.0),
    };
    let compositor = &mover.compositor;
    let layout = lay_out(painter, shown, at);
    let whole = Vector2 {
        X: painter.px(WIDTH),
        Y: painter.px(tall),
    };

    let root = compositor.CreateContainerVisual()?;
    root.SetSize(whole)?;
    let back = |brush: windows::UI::Composition::CompositionBrush| -> Result<()> {
        let visual = compositor.CreateSpriteVisual()?;
        visual.SetSize(whole)?;
        visual.SetBrush(&brush)?;
        root.Children()?.InsertAtTop(&visual)
    };
    if shown.is_glass() {
        let effect = effects::saturate(effects::input("behind")?, 1.5)?;
        back(
            effects::brush(
                compositor,
                &effect,
                &[("behind", &compositor.CreateHostBackdropBrush()?.cast()?)],
            )?
            .cast()?,
        )?;
    }
    let ground = compositor.CreateColorBrushWithColor(shown.ground())?;
    back(ground.cast()?)?;

    let container = || -> Result<ContainerVisual> {
        let visual = compositor.CreateContainerVisual()?;
        visual.SetSize(whole)?;
        root.Children()?.InsertAtTop(&visual)?;
        Ok(visual)
    };
    let (pages, header) = (container()?, container()?);
    build.text(
        &header,
        "Quartz",
        (15.0, true),
        theme.text,
        (50.0, 24.0),
        0.0,
    )?;
    let logo = compositor.CreateSpriteVisual()?;
    let size = painter.px(24.0).round();
    let colors = quartz_core::color::theme(theme.name)
        .unwrap_or(&theme)
        .logo();
    let surface = painter.surface(size, size, |canvas| canvas.logo(size, colors))?;
    logo.SetSize(Vector2 { X: size, Y: size })?;
    logo.SetOffset(Vector3 {
        X: painter.px(18.0).round(),
        Y: painter.px(12.0).round(),
        Z: 0.0,
    })?;
    logo.SetBrush(&painter.brush(&surface)?)?;
    header.Children()?.InsertAtTop(&logo)?;

    // Hangs from the top, as in neosoft.
    const FLARE: f32 = 14.0;
    let dock = compositor.CreateSpriteVisual()?;
    let size = (
        painter.px(layout.dock.width + 2.0 * FLARE),
        painter.px(DOCK),
    );
    dock.SetSize(Vector2 {
        X: size.0,
        Y: size.1,
    })?;
    dock.SetOffset(Vector3 {
        X: painter.px(layout.dock.x - FLARE),
        Y: 0.0,
        Z: 0.0,
    })?;
    let surface = painter.surface(size.0, size.1, |canvas| {
        let flare = painter.px(FLARE);
        let shape = Shape {
            edge: Some(Edge::Top),
            flare,
            ..Shape::rounded(painter.px(18.0))
        };
        let mut points = shape.points(size.0 - 2.0 * flare, size.1, 0.0);
        points.iter_mut().for_each(|point| point.X += flare);
        canvas.fill(&points, theme.text, 0.1)
    })?;
    dock.SetBrush(&painter.brush(&surface)?)?;
    header.Children()?.InsertAtTop(&dock)?;

    let bead = build.round(&header, layout.tabs[at.0], 12.0, build.tone, 1.0)?;
    let icons = [
        Icon::Drop,
        Icon::Parts,
        Icon::Panel,
        Icon::Tiles,
        Icon::Keyboard,
        Icon::File,
    ];
    let mut tabs = Vec::new();
    for (number, page) in form::pages().iter().enumerate() {
        let tab = compositor.CreateContainerVisual()?;
        tab.SetOffset(Vector3 {
            X: 0.0,
            Y: painter.px(layout.tabs[number].y),
            Z: 0.0,
        })?;
        header.Children()?.InsertAtTop(&tab)?;
        let middle = layout.tabs[number].height / 2.0;
        let icon = |rgb| {
            build.icon(
                &tab,
                icons[number % icons.len()],
                (0.0, middle - TAB_ICON / 2.0),
                TAB_ICON,
                rgb,
            )
        };
        let icons = [icon(tone(&theme, number))?, icon(theme.bg)?];
        let name = build.text(
            &tab,
            page.label,
            (TEXT, true),
            theme.bg,
            (TAB_ICON + TAB_GAP, middle),
            0.0,
        )?;
        for visual in icons.iter().chain([&name]) {
            visual.SetOpacity(0.0)?;
        }
        tabs.push(Tab {
            x: Sprung::new(tab.cast()?, X, painter.px(layout.icons[number]), mover)?,
            icons,
            name,
        });
    }
    build.icon(
        &header,
        Icon::Close,
        (layout.close.x + 9.0, layout.close.y + 9.0),
        16.0,
        theme.text,
    )?;
    let mut frame = Frame {
        root,
        pages,
        header,
        ground,
        bead,
        tabs,
    };
    frame.show(&build, &layout, at.0)?;
    let page = self::build(&build, shown, layout, at.1, scroll, tall)?;
    frame.pages.Children()?.InsertAtTop(&page.root)?;
    let root = &frame.root;

    let problem = shown.problem.as_ref();
    let problem = problem.map(|problem| format!("config.json: {problem}"));
    if let Some(text) = problem.or_else(|| shown.trouble.clone()) {
        let strip = Rect::new(12.0, tall - 48.0, WIDTH - 24.0, 36.0);
        build.round(root, strip, 12.0, theme.cpu_high_usage, 1.0)?;
        let text = build.fit(&text, (SMALL, true), strip.width - 28.0)?;
        build.text(
            root,
            &text,
            (SMALL, true),
            Rgb(0xffffff),
            (strip.x + 14.0, strip.y + 18.0),
            0.0,
        )?;
    }

    Ok((frame, page))
}

fn build(
    build: &Builder,
    shown: &Shown,
    layout: Layout,
    picked: Item,
    scroll: f32,
    tall: f32,
) -> Result<Page> {
    let (compositor, scale) = (&build.mover.compositor, build.painter.scale);
    let root = compositor.CreateContainerVisual()?;
    let view = compositor.CreateContainerVisual()?;
    view.SetOffset(Vector3 {
        X: 0.0,
        Y: build.px(HEADER),
        Z: 0.0,
    })?;
    view.SetSize(Vector2 {
        X: build.px(WIDTH),
        Y: build.px(tall) - build.px(HEADER),
    })?;
    view.SetClip(&compositor.CreateInsetClip()?)?;
    root.Children()?.InsertAtTop(&view)?;
    let scroller = compositor.CreateContainerVisual()?;
    view.Children()?.InsertAtTop(&scroller)?;
    let body = compositor.CreateContainerVisual()?;
    scroller.Children()?.InsertAtTop(&body)?;
    let widgets = fill(build, &body, (&layout, None), shown, picked)?;
    let wall = layout
        .rows
        .iter()
        .find(|place| place.row.control == Control::Map);
    let map = wall
        .map(|place| {
            let idle: Vec<Item> = shown.idle.iter().map(|(item, _)| *item).collect();
            Map::new(build, place, &shown.settings, &idle, picked)
        })
        .transpose()?;
    if let Some(map) = &map {
        scroller.Children()?.InsertAtTop(&map.root)?;
    }
    let scroll = scroll.clamp(0.0, layout.reach(tall));
    let thumb = thumb(build, &root, &layout, scroll, tall)?;
    let scroll = Sprung::new(
        scroller.cast()?,
        h!("Offset.Y"),
        (-scroll * scale).round(),
        build.mover,
    )?;
    Ok(Page {
        root,
        scroller,
        body,
        map,
        scroll,
        thumb,
        widgets,
        layout,
    })
}

fn thumb(
    build: &Builder,
    into: &ContainerVisual,
    layout: &Layout,
    scroll: f32,
    tall: f32,
) -> Result<Option<Round>> {
    if layout.reach(tall) <= 0.0 {
        return Ok(None);
    }
    let thumb = Rect::new(
        WIDTH - 11.0,
        thumb_y(layout, scroll, tall),
        4.0,
        thumb_size(layout, tall),
    );
    // Upright, so its ends are rounded by its width.
    build
        .round(into, thumb, 2.0, build.theme.text, 0.25)
        .map(Some)
}

/// The rows, with their controls as they're set.
fn fill(
    build: &Builder,
    body: &ContainerVisual,
    (layout, before): (&Layout, Option<&Layout>),
    shown: &Shown,
    picked: Item,
) -> Result<Vec<Widget>> {
    let theme = build.theme;
    // Something that was at another height comes from there, and something new fades in.
    let layer = |was: Option<f32>, now: f32| -> Result<ContainerVisual> {
        let layer = build.mover.compositor.CreateContainerVisual()?;
        body.Children()?.InsertAtTop(&layer)?;
        let visual = layer.cast()?;
        match was {
            _ if before.is_none() => {}
            Some(was) if (was - now).abs() < 0.5 => {}
            Some(was) => {
                layer.SetOffset(Vector3 {
                    X: 0.0,
                    Y: build.px(was - now),
                    Z: 0.0,
                })?;
                build.mover.ease(&visual, h!("Offset.Y"), 0.0, 0.18)?;
            }
            None => {
                layer.SetOpacity(0.0)?;
                build.mover.ease(&visual, OPACITY, 1.0, 0.18)?;
            }
        }
        Ok(layer)
    };
    let row_was = |row: &form::Row| {
        let mut rows = before?.rows.iter();
        let was = rows.find(|was| (was.row.path, was.row.label) == (row.path, row.label));
        Some(was?.control.y)
    };
    for (title, x, y) in &layout.titles {
        let was = before.and_then(|before| {
            let mut titles = before.titles.iter();
            titles.find(|was| was.0 == *title).map(|was| was.2)
        });
        let body = &layer(was, *y)?;
        build.text(
            body,
            title,
            (SMALL + 1.0, true),
            build.tone,
            (*x, y + 12.0),
            0.0,
        )?;
    }
    for well in &layout.wells {
        let inside = |place: &&RowPlace| (well.y..well.bottom()).contains(&place.control.y);
        let first = layout.rows.iter().find(inside);
        let of = first.and_then(|first| Some((row_was(first.row)?, first.control.y)));
        let was = of.map(|(was, now)| well.y + was - now);
        // One that's new all the same shows at once, or what's on it would be on nothing.
        let body = &layer(was.or(Some(well.y)), well.y)?;
        let (rgb, part) = match first {
            Some(first) if is_notice(first.row) => (theme.warning(), NOTICE),
            _ => (theme.text, 0.06),
        };
        build.round(body, *well, 18.0, rgb, part)?;
    }
    let quiet = theme.bg.mix(theme.text, 0.68);
    let mut widgets = Vec::new();
    for place in &layout.rows {
        let row = place.row;
        let body = &layer(row_was(row), place.control.y)?;
        let greyed = shown.why_not(row.path).is_some();
        if let Some(at) = place.label.filter(|_| !row.control.is_field()) {
            let rgb = if greyed { quiet } else { theme.text };
            build.text(body, row.label, (TEXT, false), rgb, at, 0.0)?;
        }
        if let Some(at) = place.note {
            let rgb = if is_notice(row) {
                let card = theme.bg.mix(theme.warning(), NOTICE);
                card.mix(theme.text, NOTICE_QUIET)
            } else {
                quiet
            };
            build.text(body, row.note, (SMALL, false), rgb, at, 0.0)?;
        }
        let faded = greyed.then(|| build.greyed(body)).transpose()?;
        let body = faded.as_ref().unwrap_or(body);
        let value = shown.value(row);
        let rect = place.control;
        let middle = rect.y + rect.height / 2.0;
        widgets.push(match row.control {
            control if control.is_switch() => {
                let on = row.control.is_on(&value);
                let track = if on {
                    build.round(body, rect, 99.0, build.tone, 1.0)?
                } else {
                    build.round(body, rect, 99.0, theme.text, 0.2)?
                };
                let knob = Rect::new(knob_x(rect, on), rect.y + INSET, KNOB, KNOB);
                Widget::Toggle {
                    track,
                    knob: build.round(
                        body,
                        knob,
                        99.0,
                        if on { theme.bg } else { theme.text },
                        1.0,
                    )?,
                }
            }
            Control::Number { .. } => {
                if row.path == "glass.tint" && shown.hard() {
                    say_tint(build, body, place)?;
                }
                let value = value.as_f64().unwrap_or_default();
                let x = row.control.part(value) as f32 * rect.width;
                build.round(
                    body,
                    Rect::new(rect.x, middle - 4.0, rect.width, 8.0),
                    4.0,
                    theme.text,
                    0.17,
                )?;
                let fill = build.round(
                    body,
                    Rect::new(rect.x, middle - 4.0, x.max(8.0), 8.0),
                    4.0,
                    build.tone,
                    1.0,
                )?;
                let knob = build.round(
                    body,
                    Rect::new(rect.x + x - 7.0, middle - 7.0, 14.0, 14.0),
                    7.0,
                    build.tone,
                    1.0,
                )?;
                let text = row.control.shown_value(value);
                let number = build.text(
                    body,
                    &text,
                    (TEXT, false),
                    theme.text,
                    (place.value_end, middle),
                    1.0,
                )?;
                Widget::Slider {
                    fill,
                    knob,
                    number,
                    value,
                }
            }
            Control::Button(action, text) => {
                let text = button_text(action, text, &shown);
                build.round(body, rect, 12.0, theme.text, 0.11)?;
                build.text(
                    body,
                    text,
                    (TEXT, true),
                    theme.text,
                    (rect.x + rect.width / 2.0, middle),
                    0.5,
                )?;
                Widget::Button
            }
            Control::Themes => {
                let current = chosen(&row.control, &value, &shown);
                let picked = shown.settings.theme.picked();
                let light = !theme.is_dark();
                for (tile, palette) in place.options.iter().zip(PALETTES) {
                    // As it would look now, and the one that's set in the variant that's picked.
                    let own = Palette::of(&picked.preset).is_some_and(|own| own.id == palette.id);
                    let side = picked.side(light).filter(|_| own);
                    let preset = side.unwrap_or_else(|| palette.first(light));
                    let preset = quartz_core::color::theme(preset).unwrap_or(&PRESETS[0]);
                    build.tile(body, *tile, preset, palette)?;
                }
                Widget::Themes(Ring::new(build, body, current, place)?)
            }
            Control::Layouts => build.layouts(body, place, shown)?,
            Control::Places => build.places(body, place, shown)?,
            Control::Colors => build.swatches(body, place, shown)?,
            Control::Refs => build.refs(body, place, shown)?,
            Control::Fonts => build.fonts(body, place, shown)?,
            Control::Field => build.field(body, place, shown)?,
            Control::Lines(kind) => build.lines(body, place, kind, shown)?,
            Control::Map => Widget::Map,
            Control::Hidden => build.hidden(body, place, shown, picked)?,
            Control::Key | Control::Text(_) => {
                let Some(look) = KeyLook::of_row(row, shown, None, None) else {
                    // Only a mistake in the table, which a test finds.
                    widgets.push(Widget::Button);
                    continue;
                };
                let (x, y) = place.label.unwrap_or_default();
                let up = if look.line.is_some() { 8.0 } else { 0.0 };
                let groove = groove_color(build, false);
                let groove = Round::new(
                    build.mover,
                    body,
                    (build.px(rect.x), build.px(rect.y)),
                    (build.px(rect.width), build.px(rect.height)),
                    build.px(12.0),
                    groove,
                )?;
                let name =
                    build.text(body, row.label, (TEXT, false), theme.text, (x, y - up), 0.0)?;
                let sprite = || -> Result<SpriteVisual> {
                    let visual = build.mover.compositor.CreateSpriteVisual()?;
                    body.Children()?.InsertAtTop(&visual)?;
                    Ok(visual)
                };
                let (text, caret, line) = (sprite()?, sprite()?, sprite()?);
                let ink = color(build.tone, 1.0);
                caret.SetBrush(&build.mover.compositor.CreateColorBrushWithColor(ink)?)?;
                caret.SetSize(Vector2 {
                    X: build.px(2.0),
                    Y: build.px(18.0),
                })?;
                write_key(build, place, &look, (&text, &caret, &line))?;
                let cross = build.icon(
                    body,
                    // A colour goes back to what it was, and the rest to nothing.
                    if row.path == "colour.hex" {
                        Icon::Rewind
                    } else {
                        Icon::Close
                    },
                    (
                        rect.end() - INSET - KEY_CLEAR + (KEY_CLEAR - 14.0) / 2.0,
                        middle - 7.0,
                    ),
                    14.0,
                    quiet,
                )?;
                cross.SetOpacity(if look.set { 1.0 } else { 0.0 })?;
                line.SetOpacity(if look.line.is_some() { 1.0 } else { 0.0 })?;
                Widget::Key {
                    groove,
                    name,
                    text,
                    caret,
                    cross,
                    line,
                    look,
                }
            }
            _ => {
                build.round(body, rect, 12.0, theme.text, 0.09)?;
                let current = chosen(&row.control, &value, &shown);
                let bead = current
                    .map(|now| build.round(body, place.options[now], 9.0, build.tone, 1.0))
                    .transpose()?;
                let mut labels = Vec::new();
                for (option, name) in names(&row.control, &shown).iter().enumerate() {
                    let at = place.options[option];
                    let rgb = if current == Some(option) {
                        theme.bg
                    } else {
                        theme.text
                    };
                    labels.push(build.text(
                        body,
                        name,
                        (TEXT, true),
                        rgb,
                        (at.x + at.width / 2.0, middle),
                        0.5,
                    )?);
                }
                Widget::Choice {
                    bead,
                    names: labels,
                    current,
                }
            }
        });
    }

    Ok(widgets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::UI::Composition::Compositor;
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };

    #[test]
    fn no_two_sections_have_the_same_icon() {
        let icons: Vec<_> = Item::all().iter().map(|item| item_icon(*item)).collect();
        for (number, icon) in icons.iter().enumerate() {
            assert!(!icons[..number].contains(icon), "{:?}", Item::all()[number]);
        }
    }

    #[test]
    fn the_window_goes_in_the_middle_and_fits() {
        let work = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let monitors = [
            // Beside a taskbar, left of the main one, upright, and small with a large scaling.
            (work(48, 0, 2560, 1440), 1.0),
            (work(-1920, 0, 0, 1040), 1.5),
            (work(2560, -300, 3640, 1620), 1.5),
            (work(0, 0, 1280, 720), 2.0),
        ];
        for (area, scale) in monitors {
            let (at, used) = super::place(area, scale);
            let inside = at.left >= area.left
                && at.right <= area.right
                && at.top >= area.top
                && at.bottom <= area.bottom;
            assert!(inside, "{at:?} in {area:?}");
            let off = (at.left - area.left) - (area.right - at.right);
            assert!(off.abs() <= 1 && used <= scale, "{at:?} in {area:?}");
            assert!((at.right - at.left) as f32 >= WIDTH * used - 1.0);
        }
        assert_eq!(super::place(monitors[0].0, 1.0).1, 1.0);
        assert_eq!(super::place(monitors[1].0, 1.5).1, 1.5);
    }

    #[test]
    fn every_page_builds_in_every_look_with_its_texts_beside_its_controls() {
        let options = DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_NONE,
        };
        let _queue = unsafe { CreateDispatcherQueueController(options) }.unwrap();
        let mover = Mover::new(Compositor::new().unwrap());
        for scale in [1.0, 1.25, 2.0] {
            let painter = Painter::new(&mover.compositor, scale).unwrap();
            for (skin, adaptive, placement) in
                [("solid", false, "center"), ("glass", true, "right")]
            {
                let settings = Settings::read(&format!(
                    r#"{{"skin":"{skin}","theme":{{"adaptive":{adaptive}}},"bar":{{"islandsPosition":"{placement}"}}}}"#
                ))
                .0;
                let monitors = (1..=4)
                    .map(|i| (format!("{i}"), format!("{i}")))
                    .chain([
                        ("all".into(), "All".into()),
                        ("primary".into(), "Main".into()),
                    ])
                    .collect();
                let drives = vec![r"C:\".to_owned(), r"D:\".to_owned()];
                let own = r#"{"tiling":{"monitors":{"vertical":"off","2":"master"}}}"#;
                let tiling = Settings::read(own).0.tiling;
                let shown = Shown {
                    lines: vec![(
                        "weather.place",
                        ("Portland, Maine, United States".into(), false),
                    )],
                    buttons: Vec::new(),
                    trouble: None,
                    fonts: std::rc::Rc::from([]),
                    mistakes: Vec::new(),
                    import: Vec::new(),
                    update: vec![("Quartz 0.1.999 is out. You have 0.1.100.".into(), false)],
                    updating: false,
                    hints: Vec::new(),
                    idle: vec![(
                        Item::named("battery").expect("it's built in"),
                        "this PC has none".into(),
                    )],
                    startup: true,
                    color: None,
                    hsl: [0.0; 3],
                    unfolded: false,
                    keys: Vec::new(),
                    settings,
                    light: None,
                    places: tiling.places(&[]),
                    place: 0,
                    tiling,
                    problem: Some("long ".repeat(80)),
                    behind: None,
                    monitors,
                    drives,
                }
                .at("monitor vertical");
                let pages = (0..pages().len())
                    .map(|index| (index, Item::named("media").unwrap()))
                    .chain(Item::all().iter().map(|item| (1, *item)));
                for at in pages {
                    let (_, page) = open(&mover, &painter, &shown, at, 1e6, HEIGHT).unwrap();
                    for place in &page.layout.rows {
                        let Some((x, y)) = place.label else { continue };
                        let width = |text: &str, size| {
                            painter.text(text, size, false).unwrap().width / scale
                        };
                        let end =
                            x + width(place.row.label, TEXT).max(width(place.row.note, SMALL));
                        assert!(
                            end < place.control.x || place.control.y > y + 10.0,
                            "{}",
                            place.row.label
                        );
                        assert!(end < WIDTH - 36.0, "{}", place.row.label);
                    }
                }
            }
        }
    }

    #[test]
    fn a_key_says_what_it_is_or_waits_for() {
        let settings = Settings::read(r#"{"keys":{"mute":"Ctrl+Alt+M"}}"#).0;
        let shown = Shown {
            settings,
            keys: vec![(Shortcut::Mute, "Another program has it already".into())],
            ..Shown::default()
        };
        let look = |path, recording| KeyLook::of(path, &shown, recording);
        let mute = look("keys.mute", None).unwrap();
        assert_eq!((mute.text.as_str(), mute.set), ("Ctrl+Alt+M", true));
        assert!(mute.line.unwrap().1);
        let next = look("keys.next", None).unwrap();
        assert_eq!((next.text.as_str(), next.set), ("Set a key", false));
        assert_eq!((next.line, look("bar.tips", None)), (None, None));
        let recording = |held, refused| Recording {
            row: 0,
            held,
            refused,
        };
        let refused = recording(Combo::default(), Some("it needs Ctrl".into()));
        let waiting = look("keys.next", Some(&refused)).unwrap();
        assert_eq!(waiting.text, "Press the keys");
        assert_eq!(waiting.line, Some(("It needs Ctrl".into(), true)));
        let ctrl = Combo {
            ctrl: true,
            ..Combo::default()
        };
        let held = recording(ctrl, None);
        let held = look("keys.mute", Some(&held)).unwrap();
        assert_eq!(held.text, "Ctrl+…");
        assert!(held.line.unwrap().0.contains("Backspace"));
    }
}
