//! The bar on one monitor: puts the state on the islands.

use crate::{
    beside::{self, Face, Piece, Row},
    figures::Figures,
    material,
    meters::{Dial, DialLook, Dials},
    pill::{self, PillLook, Runs},
    signs::Signs,
    tilemap::{MapLook, PlacedMap},
    tip::Tip,
    track::{Track, TrackLook},
    view::{Kit, Label, Leaving, TabLook, Tabs, Tag, TagLook, place},
};
use quartz_core::color::Rgb;
use quartz_core::line::Drain;
use quartz_core::{
    arrangement::most_groups,
    equalizer::BARS,
    layout::{
        Content, Hit, IconPlaces, LinePlaces, LineSize, NoteSize, Placed, Places, Span, TabPlaces,
        TabsSize, TrackParts, TrackPlaces, TrackSize, places,
    },
    line::Line,
    presets::Theme,
    settings::{AdaptiveBy, Animations, Backdrop, Edge, Gradient, Item, Settings, Skin},
    tabs::{self, Says},
    track::{self, Bars, Control},
    turntable::Turntable,
    widget::{Face as Shown, Figure, Mini, Ringed, Symbol},
};
use quartz_gfx::{
    color,
    glass::{Island, Material, SHADOW},
    moves::{Mover, OPACITY, Sprung, X, time},
    outline::Shape,
    paint::{Icon, Painter},
};
use quartz_gfx::{outline, shapes::Drained};
use quartz_platform::{
    clock::{self, ticks},
    icons::{self, Of},
};
use std::collections::HashMap;
use windows::{
    UI::Color,
    UI::Composition::{
        CompositionColorGradientStop, ContainerVisual, Desktop::DesktopWindowTarget, SpriteVisual,
    },
    Win32::Foundation::RECT,
};
use windows_core::{Interface, PCWSTR, Result, h};
use windows_numerics::Vector2;

pub use crate::parts::Pictures;

/// What's shown on every monitor, wherever it came from.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// Those that are known by now.
    pub icons: HashMap<Of, icons::Icon>,
    /// Whether every click goes through.
    pub through: bool,
    /// What's wrong with the settings file, while the bar says so.
    pub mistakes: Vec<String>,
    /// Whether there's a newer version.
    pub update: bool,
    /// What each widget shows, of those that show something, but for what's different on each monitor.
    pub widgets: Vec<(Item, Shown)>,
    /// The pictures the faces of widgets name.
    pub pictures: Pictures,
}

/// What's only about the bar of one monitor.
#[derive(Clone, Debug, Default)]
pub struct Here {
    /// Whether it's the main one, which has every section.
    pub main: bool,
    /// What the widgets show that show something else on each monitor.
    pub faces: Vec<(Item, Shown)>,
    /// Whether the keyboard is on this monitor.
    pub focused: bool,
    pub hover: Option<Hit>,
    /// What the button went down on, while it's down and the pointer still there.
    pub pressed: Option<Hit>,
    /// The widget with pictures whose flyout is open here.
    pub unfolded: Option<Item>,
}

impl Here {
    /// What every widget shows here.
    pub fn all<'a>(&'a self, state: &'a State) -> impl Iterator<Item = &'a (Item, Shown)> {
        self.faces.iter().chain(&state.widgets)
    }

    pub fn face<'a>(&'a self, state: &'a State, item: Item) -> Option<&'a Shown> {
        self.all(state).find(|one| one.0 == item).map(|one| &one.1)
    }

    pub fn tabs<'a>(&'a self, state: &'a State, item: Item) -> Option<&'a tabs::Tabs> {
        match self.face(state, item)? {
            Shown::Tabs(tabs) => Some(tabs),
            _ => None,
        }
    }
}

/// Where the bar's window goes, in screen pixels, with room for the shadow around the islands. It stays on its monitor, as
/// there can be another one right beside it.
pub fn window_rect(settings: &Settings, monitor: RECT, scale: f32) -> RECT {
    let px = |length: f32| (length * scale).round() as i32;
    let margin = if settings.bar.attached {
        0
    } else {
        px(settings.bar.margin)
    };
    let (height, room) = (px(settings.bar.height), px(SHADOW));
    let top = match settings.bar.direction {
        Edge::Top => monitor.top + margin,
        Edge::Bottom => monitor.bottom - margin - height,
    };
    RECT {
        left: monitor.left,
        right: monitor.right,
        top: (top - room).max(monitor.top),
        bottom: (top + height + room).min(monitor.bottom),
    }
}

/// What to show of a widget that isn't a ring.
fn tag(state: &State, here: &Here, item: Item) -> Option<TagLook> {
    let face = here.face(state, item)?;
    let Shown::Label { symbol, text, ink } = face else {
        return None;
    };
    Some(TagLook {
        icon: crate::view::symbol(*symbol),
        text: text.clone(),
        ink: *ink,
    })
}

/// What a widget says that shows words alone.
fn words<'a>(state: &'a State, here: &'a Here, item: Item) -> Option<&'a str> {
    let face = here.face(state, item)?;
    match face {
        Shown::Words { text } => Some(text),
        _ => None,
    }
}

/// The rings of a widget that shows several.
fn rings<'a>(state: &'a State, here: &'a Here, item: Item) -> Option<&'a [Ringed]> {
    let face = here.face(state, item)?;
    match face {
        Shown::Rings(all) => Some(all),
        _ => None,
    }
}

/// What a widget says that shows figures: the room for them, and they.
fn figures<'a>(
    state: &'a State,
    here: &'a Here,
    item: Item,
) -> Option<(&'a (String, String), &'a [Figure])> {
    let face = here.face(state, item)?;
    match face {
        Shown::Figures { room, figures } => Some((room, figures)),
        _ => None,
    }
}

/// What a widget says is playing.
fn track<'a>(state: &'a State, here: &'a Here, item: Item) -> Option<&'a track::Track> {
    let face = here.face(state, item)?;
    match face {
        Shown::Track(track) => Some(track),
        _ => None,
    }
}

/// How far the cover of each has turned, which goes on when it's made again.
type Tables = Vec<(Item, Turntable)>;

/// The small pictures of a widget that has several.
fn icons<'a>(state: &'a State, here: &'a Here, item: Item) -> Option<&'a [Mini]> {
    let face = here.face(state, item)?;
    match face {
        Shown::Icons { icons } => Some(icons),
        _ => None,
    }
}

fn line<'a>(state: &'a State, here: &'a Here, item: Item) -> Option<&'a Line> {
    match here.face(state, item)? {
        Shown::Line(line) => Some(line),
        _ => None,
    }
}

/// How long it takes to come and go as a whole.
pub const APPEAR: f64 = 0.15;

/// Its style, and whether it has bars and an icon.
type Built = (track::Style, bool, bool);

enum View {
    Tabs(Tabs, Row, Option<PlacedMap>, ContainerVisual),
    Line(Box<LineView>),
    /// With what it's built by.
    Track(Track, Built),
    Dial(Dial),
    Rings(Dials),
    Figures(Figures),
    Tag(Tag),
    Words(Label),
    Icons(Row),
}

/// Words with dots around them, with what runs beside them, where that is, and signs.
struct LineView {
    label: Label,
    dots: Vec<SpriteVisual>,
    pill: Runs,
    at: ContainerVisual,
    signs: Signs,
}

/// One item on its island.
struct Part {
    item: Item,
    island: usize,
    root: ContainerVisual,
    x: Sprung,
    view: View,
}

/// What's behind all islands. Its colours are those at the top and at the bottom.
struct Behind {
    visual: SpriteVisual,
    stops: [CompositionColorGradientStop; 2],
    colors: [Color; 2],
}

/// The sign that the settings have mistakes, or that there's a newer version.
struct Mark {
    island: usize,
    kind: Icon,
    icon: SpriteVisual,
    x: Sprung,
}

pub struct Bar {
    kit: Kit,
    settings: Settings,
    monitor: RECT,
    window: RECT,
    /// Where the islands start in the window, from its top.
    top: f32,
    everything: ContainerVisual,
    root: ContainerVisual,
    leaving: Leaving,
    behind: Option<Behind>,
    /// One for each group, if it's there.
    islands: Vec<Option<Island>>,
    /// Whether it's light behind each, once that's known. Kept for groups that go, as they may come back before anyone looks
    /// behind them again.
    light: Vec<Option<bool>>,
    /// When each island last got another theme by that.
    shaded: Vec<f64>,
    parts: Vec<Part>,
    /// The lines around islands for time that runs out: which island, and what each was drawn for.
    drains: Vec<(usize, (Drain, f32, Rgb), Drained)>,
    warning: Option<Mark>,
    /// The island that's faded, and how opaque it is.
    faded: Option<(usize, f32)>,
    /// In screen pixels, from the left of the window.
    places: Places,
}

/// Colours that change again this soon, in seconds, do so without a fade. On glass, fades lying over each other are more
/// than `dwm.exe` can draw in time, and everything on the screen lags.
const QUICK: f64 = 0.5;

impl Bar {
    pub fn new(
        mover: &Mover,
        painter: &Painter,
        target: &DesktopWindowTarget,
        settings: &Settings,
        monitor: RECT,
        scale: f32,
    ) -> Result<Self> {
        let (mover, painter) = (mover.clone(), painter.at(scale));
        let compositor = &mover.compositor;
        let everything = compositor.CreateContainerVisual()?;
        target.SetRoot(&everything)?;
        let root = compositor.CreateContainerVisual()?;
        everything.Children()?.InsertAtTop(&root)?;
        let kit = Kit {
            mover,
            painter,
            theme: settings.theme(),
            height: 0.0,
            rem: 0.0,
            ambient: true,
            glass: None,
            live: false,
            adapts: true,
            inks: None,
        };
        let mut bar = Self {
            kit,
            settings: settings.clone(),
            monitor,
            window: monitor,
            top: 0.0,
            everything,
            root,
            leaving: Leaving::default(),
            behind: None,
            islands: Vec::new(),
            light: vec![None; most_groups()],
            shaded: vec![f64::NEG_INFINITY; most_groups()],
            parts: Vec::new(),
            drains: Vec::new(),
            warning: None,
            faded: None,
            places: Places::default(),
        };
        bar.adopt(settings, monitor, scale)?;
        Ok(bar)
    }

    fn adopt(&mut self, settings: &Settings, monitor: RECT, scale: f32) -> Result<()> {
        self.settings.clone_from(settings);
        self.monitor = monitor;
        self.window = window_rect(settings, monitor, scale);
        self.dress(0);
        self.kit.painter.scale = scale;
        self.kit.height = self.kit.painter.px(settings.bar.height);
        self.top = match settings.bar.direction {
            Edge::Top if settings.bar.attached => 0.0,
            // Less of the room for the shadow is left near the edge.
            Edge::Top => self
                .kit
                .painter
                .px(settings.bar.margin)
                .min(self.kit.painter.px(SHADOW)),
            Edge::Bottom => self.kit.painter.px(SHADOW),
        };
        self.kit.glass = (settings.skin == Skin::Glass).then_some(settings.glass.tint);
        self.kit.live = settings.glass.backdrop == Backdrop::Live;
        self.kit.adapts = settings.glass.adaptive_text;
        self.kit.inks = settings.inks();
        self.kit.rem = settings.theme.font_size * scale;
        self.kit.ambient = settings.performance.animations == Animations::All;
        self.kit.mover.animate = settings.performance.animations != Animations::None;
        let size = Vector2 {
            X: (monitor.right - monitor.left) as f32,
            Y: (self.window.bottom - self.window.top) as f32,
        };
        self.everything.SetSize(size)?;
        self.root.SetSize(size)
    }

    /// Builds everything again for other settings or another monitor, and fades it over what was there.
    pub fn rebuild(
        &mut self,
        settings: &Settings,
        monitor: RECT,
        scale: f32,
        state: &State,
        here: &Here,
    ) -> Result<()> {
        let tables = self.tables();
        let old = std::mem::replace(
            &mut self.root,
            self.kit.mover.compositor.CreateContainerVisual()?,
        );
        self.adopt(settings, monitor, scale)?;
        self.everything.Children()?.InsertAtTop(&self.root)?;
        self.root.SetOpacity(0.0)?;
        self.kit
            .mover
            .ease(&self.root.cast()?, OPACITY, 1.0, 0.25)?;
        self.leaving
            .add(&self.everything, old.cast()?, &self.kit.mover)?;
        (self.islands, self.parts) = (Vec::new(), Vec::new());
        self.drains.clear();
        (self.warning, self.behind) = (None, None);
        self.show(state, here, &tables)
    }

    /// What's made from here on is for this island.
    fn dress(&mut self, island: usize) {
        self.kit.theme = self.settings.theme_over(self.light[island]);
    }

    pub fn theme(&self, island: usize) -> Theme {
        self.settings.theme_over(self.light[island])
    }

    /// Takes in whether it's light behind islands, or behind the whole bar if that's what counts, which may get other
    /// themes by that, all in one go.
    pub fn shade(&mut self, shades: &[(usize, bool)], state: &State, here: &Here) -> Result<()> {
        let mut others = Vec::new();
        for &(number, light) in shades {
            // All of them with the whole bar, so that a group that comes later is right from the start.
            let numbers = match self.settings.theme.adaptive_by {
                AdaptiveBy::Group => number..number + 1,
                AdaptiveBy::Bar => 0..most_groups(),
            };
            for number in numbers {
                let before = self.theme(number);
                self.light[number] = Some(light);
                if self.theme(number) != before && !others.contains(&number) {
                    others.push(number);
                }
            }
        }
        let now = self.kit.mover.now();
        let quick = |number: &usize| now - self.shaded[*number] < QUICK;
        self.kit.mover.at_once = others.iter().all(quick);
        let shown = self.shade_all(others, now, state, here);
        self.kit.mover.at_once = false;
        shown
    }

    /// Makes these islands anew.
    fn shade_all(
        &mut self,
        others: Vec<usize>,
        now: f64,
        state: &State,
        here: &Here,
    ) -> Result<()> {
        let (mut other, mut tables) = (false, Tables::new());
        for number in others {
            self.shaded[number] = now;
            // Before the island with the cover goes.
            if !std::mem::replace(&mut other, true) {
                tables = self.tables();
            }
            if let Some(island) = self.islands.get_mut(number).and_then(Option::take) {
                let old = island.root.cast()?;
                if self.kit.glass.is_some() {
                    // Its texts would show through the new one.
                    self.leaving.add(&self.root, old, &self.kit.mover)?;
                } else {
                    // The new one comes in over it, so that nothing shows through meanwhile.
                    self.leaving.cover(&self.root, old, &self.kit.mover)?;
                }
                self.parts.retain(|part| part.island != number);
                self.warning.take_if(|mark| mark.island == number);
            }
        }
        if other {
            self.show(state, here, &tables)
        } else {
            Ok(())
        }
    }

    fn tables(&self) -> Tables {
        let of = |part: &Part| match &part.view {
            View::Track(track, _) => Some((part.item, track.table())),
            _ => None,
        };
        self.parts.iter().filter_map(of).collect()
    }

    /// What an island is made of, and its shape.
    fn clothes(&mut self, number: usize) -> Result<(Material, Shape)> {
        self.dress(number);
        let kit = &self.kit;
        let shape = Shape {
            edge: (self.settings.bar.attached).then_some(self.settings.bar.direction),
            radius: kit.painter.px(self.settings.radius()),
            flare: kit.painter.px(self.settings.flare()),
            curves: self.places.curves[number],
            point: None,
        };
        let material = material::of(
            &self.settings,
            &kit.theme,
            self.settings.glass.tint,
            &kit.painter,
            (self.monitor, self.window),
        )?;
        Ok((material, shape))
    }

    fn island(&mut self, number: usize, span: Span) -> Result<Island> {
        let (material, shape) = self.clothes(number)?;
        let kit = &self.kit;
        let island = Island::new(
            &kit.mover,
            &kit.painter,
            material,
            (span.x, span.width),
            (self.top, kit.height),
            shape,
        )?;
        self.drains.retain(|drain| drain.0 != number);
        island.root.SetOpacity(0.0)?;
        kit.mover
            .ease(&island.root.cast()?, OPACITY, self.opacity(number), 0.2)?;
        self.root.Children()?.InsertAtTop(&island.root)?;
        Ok(island)
    }

    pub fn update(&mut self, state: &State, here: &Here) -> Result<()> {
        let tables = self.tables();
        self.show(state, here, &tables)
    }

    fn show(&mut self, state: &State, here: &Here, tables: &Tables) -> Result<()> {
        let scale = self.kit.painter.scale;
        let measure = |text: &str, bold| {
            self.kit
                .painter
                .text(text, self.settings.theme.font_size, bold)
                .map(|t| t.width / scale)
        };
        let content = Content {
            tabs: here
                .all(state)
                .filter_map(|(item, _)| Some((*item, here.tabs(state, *item)?)))
                .map(|(item, tabs)| {
                    let note = |note: &tabs::Note| {
                        let width = match &note.says {
                            Says::Sign(..) => None,
                            Says::Words(text) => Some(measure(text, false)?),
                        };
                        Ok(NoteSize {
                            width,
                            stays: note.stays,
                        })
                    };
                    let all = tabs.tabs.iter();
                    let size = TabsSize {
                        style: tabs.style,
                        thin: tabs.thin,
                        tabs: all
                            .map(|tab| Ok((measure(&tab.label, tab.current)?, tab.current)))
                            .collect::<Result<_>>()?,
                        map: tabs.map.as_ref().map(|_| self.ratio()),
                        notes: tabs.notes.iter().map(note).collect::<Result<_>>()?,
                        windows: tabs.windows.len(),
                    };
                    Ok((item, size))
                })
                .collect::<Result<_>>()?,
            lines: here
                .all(state)
                .filter_map(|(item, _)| Some((*item, line(state, here, *item)?)))
                .map(|(item, line)| {
                    let pill = line.pill.as_ref();
                    let pill = pill.map(|pill| {
                        pill::width(&self.kit.painter, self.settings.theme.font_size, pill)
                    });
                    let size = LineSize {
                        short: measure(&line.short, false)?,
                        long: measure(&line.long, false)?,
                        keeps: line.keeps,
                        dots: line.dots,
                        signs: line.signs.len(),
                        pill: pill.transpose()?,
                    };
                    Ok((item, size))
                })
                .collect::<Result<_>>()?,
            tracks: here
                .all(state)
                .filter_map(|(item, _)| Some((*item, track(state, here, *item)?)))
                .map(|(item, track)| {
                    let size = TrackSize {
                        title: measure(&track.title, false)?,
                        progress: track
                            .line
                            .map_or(Ok(0.0), |line| measure(&line.widest(), false))?,
                        style: track.style,
                        bars: track.bars.is_some(),
                        icon: track.program.is_some(),
                    };
                    Ok((item, size))
                })
                .collect::<Result<_>>()?,
            icons: here
                .all(state)
                .filter_map(|(item, _)| Some((*item, icons(state, here, *item)?.len())))
                .collect(),
            rings: here
                .all(state)
                .filter_map(|(item, _)| Some((*item, rings(state, here, *item)?.len())))
                .collect(),
            widgets: here
                .all(state)
                .map(|(item, face)| {
                    let width = match face {
                        Shown::Ring { .. }
                        | Shown::Gauge { .. }
                        | Shown::Button { .. }
                        | Shown::Bare { .. }
                        | Shown::Rings(_)
                        | Shown::Icons { .. }
                        | Shown::Track(_)
                        | Shown::Tabs(_)
                        | Shown::Line(_) => None,
                        Shown::Words { text } => Some(measure(text, true)?),
                        Shown::Figures { room, figures } => {
                            Some(Figures::width(&self.kit, room, figures.len())? / scale)
                        }
                        Shown::Label { text, .. } => Some(Tag::width(
                            self.settings.theme.font_size,
                            measure(text, false)?,
                        )),
                    };
                    Ok((*item, width))
                })
                .collect::<Result<_>>()?,
            through: state.through,
            warning: !state.mistakes.is_empty() || state.update,
            main: here.main,
        };
        let width = (self.monitor.right - self.monitor.left) as f32 / scale;
        self.places = scaled(places(&self.settings, width, &content), scale);

        self.show_behind(here)?;
        // New settings can have another number of groups a moment before it's all built again.
        let count = self.places.islands.len().max(self.islands.len());
        self.islands.resize_with(count, || None);
        self.places.islands.resize(count, None);
        self.places.curves.resize(count, [true; 2]);
        let mut fresh = Vec::new();
        for number in 0..count {
            match (self.places.islands[number], &self.islands[number]) {
                (Some(span), Some(island)) => {
                    // Another one is at the end of the bar now.
                    let other = island.curves() != self.places.curves[number];
                    let clothes = other.then(|| self.clothes(number)).transpose()?;
                    if let Some(island) = &mut self.islands[number] {
                        if let Some((material, shape)) = clothes {
                            let kit = &self.kit;
                            island.dress(&kit.mover, &kit.painter, material, shape)?;
                        }
                        island.go(span.x, span.width, &self.kit.mover)?;
                    }
                }
                (Some(span), None) => {
                    self.islands[number] = Some(self.island(number, span)?);
                    fresh.push(number);
                }
                (None, _) => {
                    if let Some(island) = self.islands[number].take() {
                        self.warning.take_if(|mark| mark.island == number);
                        self.parts.retain(|part| part.island != number);
                        self.leaving
                            .add(&self.root, island.root.cast()?, &self.kit.mover)?;
                    }
                }
            }
        }
        for index in (0..self.parts.len()).rev() {
            let item = self.parts[index].item;
            let now = self.places.item(item);
            // A widget can go from a ring to a label.
            let other = matches!(self.parts[index].view, View::Tag(_))
                != tag(state, here, item).is_some()
                || matches!(self.parts[index].view, View::Words(_))
                    != words(state, here, item).is_some()
                || matches!(self.parts[index].view, View::Figures(_))
                    != figures(state, here, item).is_some()
                || match &self.parts[index].view {
                    View::Track(_, built) => Some(*built),
                    _ => None,
                } != track(state, here, item).map(track::Track::build)
                || match &self.parts[index].view {
                    View::Tabs(row, ..) => Some(row.style()),
                    _ => None,
                } != here.tabs(state, item).map(|tabs| tabs.style)
                || match &self.parts[index].view {
                    View::Line(line) => Some(line.dots.len()),
                    _ => None,
                } != line(state, here, item)
                    .map(|line| line.dots.iter().filter(|dot| **dot).count());
            if other || now.is_none_or(|now| now.island != self.parts[index].island) {
                let part = self.parts.remove(index);
                if let Some(island) = &self.islands[part.island] {
                    self.leaving
                        .add(&island.content, part.root.cast()?, &self.kit.mover)?;
                }
            }
        }
        self.show_warning(state)?;
        self.show_drains(state, here)?;
        for placed in self.places.items.clone() {
            match self.parts.iter().position(|part| part.item == placed.item) {
                Some(index) => {
                    let mut part = self.parts.swap_remove(index);
                    part.x.go(placed.span.x, &self.kit.mover)?;
                    self.dress(placed.island);
                    self.change(&mut part.view, placed.item, state, here)?;
                    self.parts.push(part);
                }
                None => {
                    let fresh = fresh.contains(&placed.island);
                    if let Some(part) = self.part(placed, state, here, tables, fresh)? {
                        self.parts.push(part);
                    }
                }
            }
        }
        Ok(())
    }

    /// A line around each island with a section that has time running out, which goes on by itself from then.
    fn show_drains(&mut self, state: &State, here: &Here) -> Result<()> {
        for number in 0..self.islands.len() {
            let items = self.places.items.iter().filter(|one| one.island == number);
            let wanted = items
                .filter_map(|one| line(state, here, one.item)?.drain)
                .next();
            let wanted = wanted
                .zip(self.places.islands[number])
                .map(|(drain, span)| {
                    let accent = self.theme(number).accent;
                    (drain, span.width, accent)
                });
            let at = self.drains.iter().position(|one| one.0 == number);
            if at.map(|at| self.drains[at].1) == wanted {
                continue;
            }
            if let Some(at) = at {
                let old = self.drains.remove(at).2;
                if let Some(island) = &self.islands[number] {
                    island.root.Children()?.Remove(&old.visual)?;
                }
            }
            let Some(key @ (drain, width, accent)) = wanted else {
                continue;
            };
            if self.islands[number].is_none() {
                continue;
            }
            let (_, shape) = self.clothes(number)?;
            let (painter, height) = (&self.kit.painter, self.kit.height);
            let line = painter.px(2.0).round();
            let below = self.settings.bar.direction == Edge::Bottom;
            let (points, middle) = shape.ring(width, height, line / 2.0, below);
            let path = outline::path(&painter.path(&points, false)?)?;
            let flare = shape.flare;
            let room = (-flare, width + 2.0 * flare, height);
            let drawn = Drained::new(&self.kit.mover, &path, room, line, color(accent, 1.0))?;
            let (gone, seconds) = drain.at(clock::unix_ms());
            let long = points
                .windows(2)
                .map(|pair| (pair[1].X - pair[0].X).hypot(pair[1].Y - pair[0].Y))
                .sum::<f32>();
            drawn.run(&self.kit.mover, gone, seconds, (long / 2.0, middle))?;
            if let Some(island) = &self.islands[number] {
                island.root.Children()?.InsertAtTop(&drawn.visual)?;
            }
            self.drains.push((number, key, drawn));
        }
        Ok(())
    }

    /// The island nearest to the middle of the bar, which the background goes with.
    fn middle(&self) -> usize {
        let at = self.settings.arrangement.middle();
        let there = self.places.islands.iter().enumerate();
        let there = there.filter(|(_, island)| island.is_some());
        there
            .min_by_key(|(number, _)| number.abs_diff(at))
            .map_or(at, |(number, _)| number)
    }

    /// The colours of the background, at its top and bottom.
    fn behind_colors(&self, here: &Here) -> [Color; 2] {
        let theme = self.theme(self.middle());
        let (rgb, alpha) = if here.focused {
            theme.bg_focused
        } else {
            theme.bg_unfocused
        };
        let parts = match self.settings.bar.gradient {
            Gradient::Top => [1.0, 0.0],
            Gradient::Bottom => [0.0, 1.0],
            Gradient::Disabled => [0.0; 2],
        };
        parts.map(|part| color(rgb, alpha * part))
    }

    fn show_behind(&mut self, here: &Here) -> Result<()> {
        let Some(span) = self.places.background else {
            return Ok(());
        };
        let colors = self.behind_colors(here);
        let mover = &self.kit.mover;
        if let Some(behind) = &mut self.behind {
            if behind.colors != colors {
                behind.colors = colors;
                for (stop, color) in behind.stops.iter().zip(colors) {
                    let animation = mover.compositor.CreateColorKeyFrameAnimation()?;
                    animation.InsertKeyFrame(1.0, color)?;
                    animation.SetDuration(time(if mover.animate { 0.2 } else { 0.001 }))?;
                    stop.StartAnimation(h!("Color"), &animation)?;
                }
            }
            return Ok(());
        }
        let compositor = &mover.compositor;
        let brush = compositor.CreateLinearGradientBrush()?;
        brush.SetEndPoint(Vector2 { X: 0.0, Y: 1.0 })?;
        let stops = [0.0, 1.0].map(|at| {
            let color = colors[at as usize];
            compositor.CreateColorGradientStopWithOffsetAndColor(at, color)
        });
        let [first, last] = stops;
        let stops = [first?, last?];
        for stop in &stops {
            brush.ColorStops()?.Append(stop)?;
        }
        let visual = compositor.CreateSpriteVisual()?;
        visual.SetBrush(&brush)?;
        place(
            &visual.cast()?,
            span.x,
            self.top,
            span.width,
            self.kit.height,
        )?;
        visual.SetOpacity(0.0)?;
        let to = self.faded.map_or(1.0, |(_, opacity)| opacity);
        mover.ease(&visual.cast()?, OPACITY, to, 0.2)?;
        self.root.Children()?.InsertAtBottom(&visual)?;
        self.behind = Some(Behind {
            visual,
            stops,
            colors,
        });
        Ok(())
    }

    fn show_warning(&mut self, state: &State) -> Result<()> {
        // Mistakes come first, and the settings speak of the update too.
        let kind = match state.mistakes.is_empty() {
            true => Icon::Update,
            false => Icon::Warning,
        };
        let wanted = self.places.warning;
        if let Some((island, _)) = wanted {
            self.dress(island);
        }
        let kit = &self.kit;
        if let Some(mark) = &mut self.warning
            && let Some((_, span)) =
                wanted.filter(|(island, _)| (*island, kind) == (mark.island, mark.kind))
        {
            return mark.x.go(span.x, &kit.mover);
        }
        if let Some(mark) = self.warning.take()
            && let Some(island) = &self.islands[mark.island]
        {
            self.leaving
                .add(&island.content, mark.icon.cast()?, &kit.mover)?;
        }
        let Some((number, span)) = wanted else {
            return Ok(());
        };
        let Some(island) = &self.islands[number] else {
            return Ok(());
        };
        let icon = kit.mover.compositor.CreateSpriteVisual()?;
        let size = span.width;
        let surface = kit.painter.surface(size, size, |canvas| {
            let rgb = match kind {
                Icon::Warning => kit.theme.battery_mid.mix(kit.theme.text, 0.25),
                _ => kit.theme.warning(),
            };
            canvas.icon(kind, 0.0, 0.0, size, rgb)
        })?;
        icon.SetBrush(&kit.painter.brush(&surface)?)?;
        let y = ((kit.height - size) / 2.0).round();
        place(&icon.cast()?, span.x, y, size, size)?;
        icon.SetOpacity(0.0)?;
        kit.mover.ease(&icon.cast()?, OPACITY, 1.0, 0.2)?;
        island.content.Children()?.InsertAtTop(&icon)?;
        let x = Sprung::new(icon.cast()?, X, span.x, &kit.mover)?;
        self.warning = Some(Mark {
            island: number,
            kind,
            icon,
            x,
        });
        Ok(())
    }

    fn opacity(&self, island: usize) -> f32 {
        self.faded
            .filter(|(faded, _)| *faded == island)
            .map_or(1.0, |(_, opacity)| opacity)
    }

    /// Fades one island to this opacity, and brings back the one before it.
    pub fn fade(&mut self, faded: Option<(usize, f32)>) -> Result<()> {
        if faded == self.faded {
            return Ok(());
        }
        let before = std::mem::replace(&mut self.faded, faded);
        if let Some(behind) = &self.behind {
            // All of it, as the other islands have a fill of their own.
            let to = faded.map_or(1.0, |(_, opacity)| opacity);
            let visual = behind.visual.cast()?;
            self.kit.mover.ease(&visual, OPACITY, to, 0.2)?;
        }
        for (number, _) in [before, faded].into_iter().flatten() {
            // The one before may have gone, with its group.
            if let Some(Some(island)) = self.islands.get(number) {
                let to = self.opacity(number);
                self.kit
                    .mover
                    .ease(&island.root.cast()?, OPACITY, to, 0.2)?;
            }
        }
        Ok(())
    }

    pub fn faded(&self) -> Option<usize> {
        self.faded.map(|(island, _)| island)
    }

    /// Fades all of it in or out.
    pub fn appear(&self, on: bool) -> Result<()> {
        let to = if on { 1.0 } else { 0.0 };
        self.kit
            .mover
            .ease(&self.everything.cast()?, OPACITY, to, APPEAR)
    }

    /// Takes over settings that don't change how it looks.
    pub fn keep(&mut self, settings: &Settings) {
        self.settings.clone_from(settings);
    }

    /// The two that are one piece here, with both there.
    pub fn joined(&self) -> Option<[Item; 2]> {
        self.places.joined
    }

    /// The section with what's playing that the pointer is on.
    pub fn track_under(&self, here: &Here) -> Option<Item> {
        self.places.track_under(here.hover)
    }

    /// Where a section is on the screen, or the map of the windows: its island, the top and the bottom of that, and the middle
    /// of the section or the map. Of two that are joined it's that of both.
    pub fn anchor(&self, item: Item, map: bool) -> Option<(usize, (i32, i32), i32)> {
        let (placed, start) = self.start_of(item)?;
        let place = self.box_of(self.places.islands[placed.island]?);
        let whole = Span {
            x: 0.0,
            ..placed.span
        };
        let beside = self
            .places
            .tabs_of(item)
            .filter(|_| map)
            .and_then(|tabs| tabs.map);
        let of = beside.unwrap_or(whole);
        let mut middle = start + of.x + of.width / 2.0;
        if let Some(pair) = self.joined()
            && pair.contains(&item)
            && let [Some((one, a)), Some((two, b))] = pair.map(|item| self.start_of(item))
        {
            middle = (a.min(b) + (a + one.span.width).max(b + two.span.width)) / 2.0;
        }
        let (top, bottom) = (place.top + self.window.top, place.bottom + self.window.top);
        Some((placed.island, (top, bottom), middle as i32))
    }

    /// The same for the warning sign, while there is one.
    pub fn warning_anchor(&self) -> Option<(usize, (i32, i32), i32)> {
        let (number, span) = self.places.warning?;
        let island = self.places.islands[number]?;
        let place = self.box_of(island);
        let middle = self.window.left as f32 + island.x + span.x + span.width / 2.0;
        let sides = (place.top + self.window.top, place.bottom + self.window.top);
        Some((number, sides, middle as i32))
    }

    /// A line of text beside it, about what's at `x` from the left of its window.
    pub fn tip(&self, class: PCWSTR, text: String, x: f32) -> Result<Tip> {
        let top = self.window.top + self.kit.painter.px(SHADOW) as i32;
        let bar = RECT {
            top,
            bottom: top + self.kit.height as i32,
            ..self.window
        };
        let kit = &self.kit;
        Tip::new(
            class,
            &kit.mover,
            &kit.painter,
            &self.theme(self.places.island_at(x).unwrap_or_default()),
            text,
            (self.monitor, bar, self.window.left + x as i32),
        )
    }

    fn part(
        &mut self,
        Placed {
            item,
            island: number,
            span,
        }: Placed,
        state: &State,
        here: &Here,
        tables: &Tables,
        fresh: bool,
    ) -> Result<Option<Part>> {
        self.dress(number);
        let Some(island) = &self.islands[number] else {
            return Ok(None);
        };
        let kit = &self.kit;
        let root = kit.mover.compositor.CreateContainerVisual()?;
        root.SetSize(Vector2 {
            X: span.width,
            Y: kit.height,
        })?;
        // On a new island it comes in with that. A fade within a fade is another picture for `dwm.exe` to make each time.
        if !fresh {
            root.SetOpacity(0.0)?;
            kit.mover.ease(&root.cast()?, OPACITY, 1.0, 0.2)?;
        }
        let parts = island.content.Children()?;
        if track(state, here, item).is_some() {
            // Its cover can be behind the one beside it too.
            parts.InsertAtBottom(&root)?;
        } else {
            parts.InsertAtTop(&root)?;
        }
        let view = match item {
            _ if let Some(tabs) = here.tabs(state, item) => View::Tabs(
                Tabs::new(kit, tabs.style, &root)?,
                Row::new(kit, &root)?,
                None,
                root.clone(),
            ),
            _ if let Some(places) =
                line(state, here, item).and_then(|_| self.places.line_of(item)) =>
            {
                let dots = places
                    .dots
                    .iter()
                    .map(|dot| beside::dot(kit, &root, dot.width));
                let at = kit.mover.compositor.CreateContainerVisual()?;
                root.Children()?.InsertAtTop(&at)?;
                let dots = dots.collect::<Result<_>>()?;
                View::Line(Box::new(LineView {
                    label: Label::new(kit, &root)?,
                    dots,
                    pill: Runs::new(&at),
                    at,
                    signs: Signs::new(&root),
                }))
            }
            _ if let Some(track) = track(state, here, item) => {
                let Some(look) = self.track_look(item, track, state, here) else {
                    return Ok(None);
                };
                let table = tables
                    .iter()
                    .find(|one| one.0 == item)
                    .map(|one| one.1)
                    .unwrap_or_default();
                View::Track(
                    Track::new(kit, &root, look, table, &mut self.leaving)?,
                    track.build(),
                )
            }
            _ if icons(state, here, item).is_some() => View::Icons(Row::new(kit, &root)?),
            _ if tag(state, here, item).is_some() => View::Tag(Tag::new(kit, &root)?),
            _ if words(state, here, item).is_some() => View::Words(Label::new(kit, &root)?),
            _ if rings(state, here, item).is_some() => View::Rings(Dials::new(&root)?),
            _ if figures(state, here, item).is_some() => View::Figures(Figures::new(&root)),
            _ => match self.dial_look(item, state, here) {
                Some(look) => View::Dial(Dial::new(kit, &root, look)?),
                None => return Ok(None),
            },
        };
        let x = Sprung::new(root.cast()?, X, span.x, &self.kit.mover)?;
        let mut part = Part {
            item,
            island: number,
            root,
            x,
            view,
        };
        self.change(&mut part.view, item, state, here)?;
        Ok(Some(part))
    }

    fn change(&mut self, view: &mut View, item: Item, state: &State, here: &Here) -> Result<()> {
        match view {
            View::Tabs(row, beside, map, root) => {
                let Some((tabs, places)) = here.tabs(state, item).zip(self.places.tabs_of(item))
                else {
                    return Ok(());
                };
                let theme = &self.kit.theme;
                let looks =
                    tabs.tabs
                        .iter()
                        .zip(&places.tabs)
                        .enumerate()
                        .map(|(index, (tab, place))| TabLook {
                            key: tab.key.clone(),
                            label: tab.label.clone(),
                            place: *place,
                            color: quartz_core::colors::of(theme, &tab.color).unwrap_or(theme.text),
                            current: tab.current,
                            hovered: here.hover == Some(Hit::Tab(item, index)),
                            dim: tab.dim,
                        });
                row.update(&self.kit, looks.collect(), &mut self.leaving)?;
                match places.map.zip(tabs.map.as_ref()) {
                    Some((span, shown)) => {
                        let hovered = here.hover == Some(Hit::Map(item));
                        let look = MapLook {
                            map: shown.clone(),
                            ratio: self.ratio(),
                            rgb: if hovered {
                                theme.accent
                            } else {
                                theme.tiling_direction
                            },
                        };
                        let map = match map {
                            Some(map) => map,
                            None => map.insert(PlacedMap::new(&self.kit, root, span.x)?),
                        };
                        map.update(&self.kit, look, span, &mut self.leaving)?;
                    }
                    None => {
                        if let Some(map) = map.take() {
                            map.leave(root, &self.kit.mover, &mut self.leaving)?;
                        }
                    }
                }
                let pieces = self.beside_tabs(item, tabs, places, state, here);
                beside.update(&self.kit, pieces, &mut self.leaving)
            }
            View::Line(view) => {
                let Some((line, places)) = line(state, here, item).zip(self.places.line_of(item))
                else {
                    return Ok(());
                };
                let LineView {
                    label,
                    dots,
                    pill,
                    at,
                    signs,
                } = &mut **view;
                for (dot, span) in dots.iter().zip(&places.dots) {
                    let x = span.x.round();
                    self.kit.mover.ease(&dot.cast()?, X, x, 0.001)?;
                }
                // By that of the one it's one piece with.
                let mut pair = self
                    .places
                    .joined
                    .filter(|pair| pair.contains(&item))
                    .into_iter()
                    .flatten();
                let covered = pair
                    .any(|other| track(state, here, other).is_some_and(track::Track::is_covered));
                if label.covered(covered) {
                    for (dot, span) in dots.iter().zip(&places.dots) {
                        beside::paint_dot(&self.kit, dot, span.width, covered)?;
                    }
                }
                label.update(&self.kit, line.text(places.long), places.text.x)?;
                signs.update(&self.kit, &line.signs, places.signs, &mut self.leaving)?;
                if let Some(span) = places.pill {
                    // It comes where it belongs, and only then moves with the text.
                    let x = span.x.round();
                    if pill.drawn().is_some() {
                        self.kit.mover.ease(&at.cast()?, X, x, 0.001)?;
                    } else {
                        at.SetOffset(
                            windows_numerics::Vector3 {
                                X: x,
                                Y: 0.0,
                                Z: 0.0,
                            }
                            .into(),
                        )?;
                    }
                }
                let look = line.pill.clone().filter(|_| places.pill.is_some());
                let look = look.map(|pill| PillLook {
                    pill,
                    covered,
                    hovered: here.hover == Some(Hit::Item(item)),
                });
                pill.update(&self.kit, look, &mut self.leaving)
            }
            View::Words(label) => {
                let theme = &self.kit.theme;
                let color = quartz_core::colors::of(theme, item.name()).unwrap_or(theme.text);
                let text = words(state, here, item).unwrap_or_default();
                label.write(&self.kit, text, 0.0, color, true)
            }
            View::Icons(row) => {
                let pieces = self.icon_pieces(item, state, here);
                row.update(&self.kit, pieces, &mut self.leaving)
            }
            View::Rings(dials) => {
                let hovered = here.hover == Some(Hit::Item(item));
                let look = |one| DialLook::ringed(&self.kit.theme, one, hovered);
                let all = rings(state, here, item).unwrap_or_default();
                dials.update(&self.kit, all.iter().map(look).collect(), &mut self.leaving)
            }
            View::Tag(view) => match tag(state, here, item) {
                Some(look) => view.update(&self.kit, look),
                None => Ok(()),
            },
            View::Figures(view) => match figures(state, here, item) {
                Some((room, all)) => {
                    let theme = &self.kit.theme;
                    let color = quartz_core::colors::of(theme, item.name()).unwrap_or(theme.text);
                    view.update(&self.kit, room, all, color)
                }
                None => Ok(()),
            },
            View::Track(view, _) => {
                let look = track(state, here, item)
                    .and_then(|track| self.track_look(item, track, state, here));
                look.map_or(Ok(()), |look| {
                    view.update(&self.kit, look, &mut self.leaving)
                })
            }
            View::Dial(dial) => match self.dial_look(item, state, here) {
                Some(look) => dial.update(&self.kit, look, &mut self.leaving),
                None => Ok(()),
            },
        }
    }

    /// The monitor's width over its height.
    fn ratio(&self) -> f32 {
        let height = (self.monitor.bottom - self.monitor.top).max(1);
        (self.monitor.right - self.monitor.left) as f32 / height as f32
    }

    /// The windows on the map, where they're drawn or going, on the screen: id, left, top, width, height and how much
    /// each stands out.
    pub fn mapped(&self) -> Vec<(String, [f32; 4], f32)> {
        let map = self.parts.iter().find_map(|part| match &part.view {
            View::Tabs(_, _, map, _) => Some((self.start_of(part.item)?.1, map.as_ref()?)),
            _ => None,
        });
        let Some((x, map)) = map else {
            return Vec::new();
        };
        let y = self.window.top as f32 + self.top;
        let drawn = map.drawn();
        drawn
            .map(|(id, [left, top, w, h], alpha)| (id.to_owned(), [x + left, y + top, w, h], alpha))
            .collect()
    }

    /// On which island a section is, and where it starts on the screen.
    fn start_of(&self, item: Item) -> Option<(Placed, f32)> {
        let placed = self.places.item(item)?;
        let island = self.places.islands[placed.island]?;
        let x = self.window.left as f32 + island.x + placed.span.x;
        Some((placed, x))
    }

    fn dial_look(&self, item: Item, state: &State, here: &Here) -> Option<DialLook> {
        if item == Item::Gear {
            return Some(DialLook::gear(
                &self.kit.theme,
                here.pressed == Some(Hit::Item(item)),
            ));
        }
        if let Some(spec) = item.widget() {
            let on = |hit| hit == Some(Hit::Item(item));
            let touched = (on(here.hover), on(here.pressed));
            let (color, percent, number) = match *here.face(state, item)? {
                Shown::Ring {
                    color,
                    percent,
                    number,
                } => (color, percent, number),
                Shown::Gauge {
                    ref color,
                    percent,
                    alert,
                    symbol,
                } => {
                    let icon = symbol.map_or(Icon::Drawn(spec.icon), crate::view::symbol);
                    return Some(DialLook::gauge(
                        &self.kit.theme,
                        icon,
                        color,
                        (percent, alert),
                        on(here.hover),
                    ));
                }
                Shown::Button { ring } => {
                    return Some(DialLook::button(
                        &self.kit.theme,
                        Icon::Drawn(spec.icon),
                        ring,
                        touched.1,
                    ));
                }
                Shown::Bare {
                    symbol,
                    number,
                    ink,
                    alert,
                } => {
                    let shown = (number, ink, alert);
                    return Some(DialLook::bare(
                        &self.kit.theme,
                        crate::view::symbol(symbol),
                        shown,
                        touched,
                    ));
                }
                _ => return None,
            };
            let ring = (color, percent, number);
            return Some(DialLook::widget(&self.kit.theme, spec.icon, ring, touched));
        }
        None
    }

    /// The pictures of a widget, and what opens its flyout with the rest, which points to where that is.
    fn icon_pieces(&self, item: Item, state: &State, here: &Here) -> Vec<Piece> {
        let theme = self.kit.theme;
        let Some(places) = self.places.icons_of(item) else {
            return Vec::new();
        };
        let pins = icons(state, here, item)
            .unwrap_or_default()
            .iter()
            .zip(&places.pins)
            .enumerate();
        let mut pieces: Vec<_> = pins
            .map(|(at, (icon, span))| {
                let picture = icon
                    .picture
                    .as_ref()
                    .and_then(|key| state.pictures.get(key));
                let picture = picture.map(|picture| Face::Picture(picture.clone()));
                Piece {
                    key: format!("pin {}", icon.key),
                    span: *span,
                    face: picture.unwrap_or(Face::Sign(Icon::Window, theme.process)),
                    opacity: if here.hover == Some(Hit::Icon(item, at)) {
                        1.0
                    } else {
                        0.85
                    },
                }
            })
            .collect();
        if let Some(span) = places.more {
            let unfolded = here.unfolded == Some(item);
            let on = unfolded || here.hover == Some(Hit::Item(item));
            let up = (self.settings.bar.direction == Edge::Bottom) != unfolded;
            pieces.push(Piece {
                key: "more".into(),
                span,
                face: Face::Sign(
                    Icon::Chevron(up),
                    if on { theme.accent } else { theme.text },
                ),
                opacity: 1.0,
            });
        }
        pieces
    }

    /// What's drawn of a widget's pictures: the key of each, where it is along the screen, how wide, and how much it shows.
    pub fn icons_drawn(&self, item: Item) -> Vec<(String, [f32; 3])> {
        let part = self.parts.iter().find(|part| part.item == item);
        let (Some(View::Icons(row)), Some((_, start))) =
            (part.map(|part| &part.view), self.start_of(item))
        else {
            return Vec::new();
        };
        let one = |piece: &Piece| {
            let look = [start + piece.span.x, piece.span.width, piece.opacity];
            (piece.key.clone(), look)
        };
        row.drawn().map(one).collect()
    }

    /// Where a picture of a widget is on the screen.
    pub fn pin_place(&self, item: Item, at: usize) -> Option<RECT> {
        let (placed, start) = self.start_of(item)?;
        let bar = self.box_of(self.places.islands[placed.island]?);
        let span = self.places.icons_of(item)?.pins.get(at)?;
        let left = start + span.x;
        Some(RECT {
            left: left.round() as i32,
            right: (left + span.width).round() as i32,
            top: bar.top + self.window.top,
            bottom: bar.bottom + self.window.top,
        })
    }

    /// What's beside the tabs of a widget, but for the map.
    fn beside_tabs(
        &self,
        item: Item,
        tabs: &tabs::Tabs,
        places: &TabPlaces,
        state: &State,
        here: &Here,
    ) -> Vec<Piece> {
        let theme = self.kit.theme;
        let on = |hit: Hit| here.hover == Some(hit);
        let piece = |key: String, span: Span, face: Face| Piece {
            key,
            span,
            face,
            opacity: 1.0,
        };
        let mut pieces = Vec::new();
        for (index, (note, span)) in tabs.notes.iter().zip(&places.notes).enumerate() {
            let Some(span) = *span else { continue };
            let face = match &note.says {
                Says::Sign(symbol, color) => {
                    let rgb = quartz_core::colors::of(&theme, color).unwrap_or(theme.text);
                    Face::Sign(crate::view::symbol(*symbol), rgb)
                }
                Says::Words(text) => {
                    let rgb = if on(Hit::Note(item, index)) {
                        theme.accent
                    } else {
                        theme.text
                    };
                    Face::Text(text.clone(), rgb, self.kit.rem)
                }
            };
            pieces.push(piece(format!("note {}", note.key), span, face));
        }
        for (place, index) in shown_windows(tabs, places).into_iter().enumerate() {
            let window = &tabs.windows[index];
            let bright = window.focused || on(Hit::Window(item, place));
            let of = Of::Window(window.key.clone(), window.handle);
            let face = match state.icons.get(&of) {
                None => Face::Nothing,
                Some(Some(picture)) => Face::Picture(picture.clone()),
                Some(None) if bright => Face::Sign(Icon::Window, theme.focused_process),
                Some(None) => Face::Sign(Icon::Window, theme.process),
            };
            // Its own colours stay as they are, so this is what says where the focus is.
            let faded = matches!(face, Face::Picture(_)) && !bright;
            pieces.push(Piece {
                opacity: if faded { 0.55 } else { 1.0 },
                ..piece(window.key.clone(), places.windows[place], face)
            });
        }
        if let Some(span) = places.more {
            let more = tabs.windows.len() - places.windows.len();
            let face = Face::Text(format!("+{more}"), theme.text, 0.9 * self.kit.rem);
            pieces.push(piece("more".into(), span, face));
        }
        pieces
    }

    /// Which window's icon has this place beside a widget's tabs.
    pub fn window_at<'a>(
        &self,
        item: Item,
        place: usize,
        state: &'a State,
        here: &'a Here,
    ) -> Option<&'a tabs::Window> {
        let tabs = here.tabs(state, item)?;
        let index = *shown_windows(tabs, self.places.tabs_of(item)?).get(place)?;
        tabs.windows.get(index)
    }

    /// Whether how far this is shows, and as numbers.
    pub fn shows_progress(&self, item: Item, track: &track::Track, here: &Here) -> (bool, bool) {
        if self.places.track(item).is_none() {
            return (false, false);
        }
        let modern = matches!(track.style, track::Style::Modern | track::Style::Off);
        let time = match here.hover {
            Some(Hit::Item(on)) => on == item,
            Some(Hit::Control(on, _)) => modern && on == item,
            _ => false,
        };
        (!modern || time, time)
    }

    /// What's drawn beside the words of a widget: its signs, and what runs.
    pub fn beside_line(&self, item: Item) -> (&[Symbol], Option<&PillLook>) {
        let mut parts = self.parts.iter().filter(|part| part.item == item);
        let drawn = parts.find_map(|part| match &part.view {
            View::Line(line) => Some((line.signs.drawn(), line.pill.drawn())),
            _ => None,
        });
        drawn.unwrap_or_default()
    }

    /// Shows how far something is by now, and nothing else.
    pub fn advance(&mut self, item: Item, state: &State, here: &Here) -> Result<()> {
        let Some(index) = self.parts.iter().position(|part| part.item == item) else {
            return Ok(());
        };
        let mut part = self.parts.swap_remove(index);
        self.dress(part.island);
        let done = self.change(&mut part.view, part.item, state, here);
        self.parts.push(part);
        done
    }

    fn track_look(
        &self,
        item: Item,
        track: &track::Track,
        state: &State,
        here: &Here,
    ) -> Option<TrackLook> {
        let places = self.places.track(item)?.clone();
        let (progress, time) = self.shows_progress(item, track, here);
        let now = ticks();
        Some(TrackLook {
            player: track.of.clone(),
            title: track.title.clone(),
            time: track
                .line
                .filter(|_| time)
                .map(|line| line.text(now, track.playing)),
            progress: track.line.filter(|_| progress).map_or(0.0, |line| {
                (line.position(now, track.playing) / line.end) as f32
            }),
            cover: track
                .picture
                .as_ref()
                .and_then(|key| state.pictures.get(key))
                .cloned(),
            style: track.style,
            art: track.cover,
            icon: track
                .program
                .as_ref()
                .and_then(|name| state.icons.get(&Of::Player(name.clone())))
                .cloned(),
            sign: item
                .widget()
                .map_or(Icon::Music, |spec| Icon::Drawn(spec.icon)),
            playing: track.playing,
            spin: track.spins,
            hovered: self.track_under(here) == Some(item),
            on: match here.hover {
                Some(Hit::Control(on, which)) if on == item => {
                    Control::ALL.iter().position(|one| *one == which)
                }
                _ => None,
            },
            dance: track.bars != Some(Bars::Follow),
            places,
            radius: self.kit.painter.px(self.settings.radius()),
        })
    }

    pub fn heights(&self, item: Item, heights: [f32; BARS]) -> Result<()> {
        let part = self.parts.iter().find(|part| part.item == item);
        match part.map(|part| &part.view) {
            Some(View::Track(track, _)) => track.heights(heights),
            _ => Ok(()),
        }
    }

    pub fn wind(&mut self) -> Result<()> {
        for part in &mut self.parts {
            if let View::Track(track, _) = &mut part.view {
                track.wind(&self.kit)?;
            }
        }
        Ok(())
    }

    /// How many things are fading out, or have and are still there.
    pub fn leaving(&self) -> usize {
        self.leaving.len()
    }

    pub fn clean(&mut self) {
        self.leaving.clean(self.kit.mover.now());
    }

    pub fn window(&self) -> RECT {
        self.window
    }

    pub fn places(&self) -> &Places {
        &self.places
    }

    /// The islands with their numbers, on the screen.
    pub fn spots(&self) -> Vec<(usize, RECT)> {
        let islands = self.places.islands.iter().enumerate();
        let numbers = islands.filter_map(|(number, island)| island.map(|_| number));
        let on_screen = |island: RECT| RECT {
            left: island.left + self.window.left,
            right: island.right + self.window.left,
            top: island.top + self.window.top,
            bottom: island.bottom + self.window.top,
        };
        numbers
            .zip(self.islands().into_iter().map(on_screen))
            .collect()
    }

    /// The islands, from the top left of the window.
    pub fn islands(&self) -> Vec<RECT> {
        let spans = self.places.islands.iter().flatten();
        spans.map(|span| self.box_of(*span)).collect()
    }

    fn box_of(&self, span: Span) -> RECT {
        RECT {
            left: span.x as i32,
            right: span.end() as i32,
            top: self.top as i32,
            bottom: (self.top + self.kit.height) as i32,
        }
    }

    /// Which ends of each island are drawn with curves.
    pub fn curves(&self) -> Vec<[bool; 2]> {
        let drawn = |(number, wanted): (usize, &[bool; 2])| {
            let island = self.islands.get(number).and_then(Option::as_ref);
            island.map_or(*wanted, Island::curves)
        };
        self.places.curves.iter().enumerate().map(drawn).collect()
    }

    /// What takes the pointer, and whether that's rounded. A background does too, as it's part of the bar.
    pub fn region(&self) -> Vec<(RECT, bool)> {
        let rounded = !self.settings.bar.attached;
        let islands = self.places.islands.iter().zip(&self.places.curves);
        let background = self
            .places
            .background
            .map(|span| (self.box_of(span), false));
        islands
            .filter_map(|(span, curves)| {
                Some((self.box_of((*span)?), rounded && *curves == [true; 2]))
            })
            .chain(background)
            .collect()
    }
}

/// Which windows have a place, in the order of those.
fn shown_windows(tabs: &tabs::Tabs, places: &TabPlaces) -> Vec<usize> {
    let slots = places.windows.len() + usize::from(places.more.is_some());
    let focused = tabs.windows.iter().position(|window| window.focused);
    let mut shown = tabs::shown(tabs.windows.len(), focused, slots);
    shown.truncate(places.windows.len());
    shown
}

/// The same places in screen pixels.
fn scaled(places: Places, scale: f32) -> Places {
    let whole = |span: Span| {
        let x = (span.x * scale).round();
        Span {
            x,
            width: (span.end() * scale).round() - x,
        }
    };
    Places {
        islands: places
            .islands
            .into_iter()
            .map(|island| island.map(whole))
            .collect(),
        curves: places.curves,
        background: places.background.map(whole),
        items: places
            .items
            .into_iter()
            .map(|placed| Placed {
                span: whole(placed.span),
                ..placed
            })
            .collect(),
        tabs: places
            .tabs
            .into_iter()
            .map(|(item, of)| {
                let all = |spans: Vec<Span>| spans.into_iter().map(whole).collect();
                let of = TabPlaces {
                    tabs: all(of.tabs),
                    map: of.map.map(whole),
                    notes: of.notes.into_iter().map(|note| note.map(whole)).collect(),
                    words: of.words,
                    windows: all(of.windows),
                    more: of.more.map(whole),
                };
                (item, of)
            })
            .collect(),
        rem: places.rem * scale,
        lines: places
            .lines
            .into_iter()
            .map(|(item, of)| {
                let of = LinePlaces {
                    text: whole(of.text),
                    long: of.long,
                    dots: of.dots.into_iter().map(whole).collect(),
                    signs: of.signs.map(whole),
                    pill: of.pill.map(whole),
                };
                (item, of)
            })
            .collect(),
        icons: places
            .icons
            .into_iter()
            .map(|(item, of)| {
                let pins = of.pins.into_iter().map(whole).collect();
                (
                    item,
                    IconPlaces {
                        pins,
                        more: of.more.map(whole),
                    },
                )
            })
            .collect(),
        warning: places.warning.map(|(island, span)| (island, whole(span))),
        joined: places.joined,
        tracks: places
            .tracks
            .into_iter()
            .map(|(item, track)| {
                let parts = |parts: TrackParts| TrackParts {
                    controls: parts.controls.map(|control| control.map(whole)),
                    equalizer: parts.equalizer.map(whole),
                    icon: parts.icon.map(whole),
                    title: whole(parts.title),
                };
                let track = TrackPlaces {
                    ends: track.ends,
                    joined: track.joined,
                    rest: parts(track.rest),
                    hovered: parts(track.hovered),
                    shell: track.shell.map(whole),
                    cover: whole(track.cover),
                };
                (item, track)
            })
            .collect(),
    }
}
