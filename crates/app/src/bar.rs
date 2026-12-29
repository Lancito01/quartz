//! The bar on one monitor: puts the state on the islands.

use crate::{
    beside::{self, Face, Piece, Row},
    capture::Signs,
    material,
    meters::{Dial, DialLook, Dials, Rates, RatesLook},
    pill::{self, AtHome, PillLook},
    player::{Media, MediaLook},
    tilemap::{MapLook, PlacedMap},
    tip::Tip,
    view::{Kit, Label, Leaving, Sky, SkyLook, WorkspaceLook, Workspaces, place},
};
use quartz_core::{
    arrangement::MOST_GROUPS,
    equalizer::BARS,
    glaze::{Mode, Workspace},
    home::{Phase, Pill},
    layout::{
        Beside, ClockPlaces, Content, Hit, MediaParts, MediaPlaces, Placed, Places, Span,
        TrayPlaces, places,
    },
    limits::Ring,
    presets::Theme,
    settings::{
        AdaptiveBy, Animations, Backdrop, BackgroundSpan, BarArt, Edge, Gradient, Item, LimitCount,
        MediaStyle, Settings, Skin,
    },
    tiling::{Spot, layouts::Size, map::map},
    turntable::Turntable,
    weather::{Reading, temperature},
};
use quartz_gfx::{
    color,
    glass::{Island, Material, SHADOW},
    moves::{Mover, OPACITY, Sprung, X, time},
    outline::Shape,
    paint::{Icon, Painter},
};
use quartz_platform::{
    clock::ticks,
    icons::{self, Of},
    image::Picture,
    load::Load,
    media::Playing,
    volume::Level,
};
use std::{collections::HashMap, sync::Arc};
use windows::{
    UI::Color,
    UI::Composition::{
        CompositionColorGradientStop, ContainerVisual, Desktop::DesktopWindowTarget, SpriteVisual,
    },
    Win32::Foundation::RECT,
};
use windows_core::{Interface, PCWSTR, Result, h};
use windows_numerics::Vector2;

/// What's shown on every monitor, wherever it came from.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The time and the date.
    pub clock: [String; 2],
    pub playing: Option<Playing>,
    /// Those that are known by now.
    pub icons: HashMap<Of, icons::Icon>,
    /// GlazeWM's modes that are on, and whether it leaves windows alone.
    pub modes: Vec<Mode>,
    pub paused: bool,
    pub load: Load,
    /// None without anything to play to.
    pub volume: Option<Level>,
    /// None until it's known.
    pub weather: Option<Reading>,
    /// Like `en-US`, and empty while that isn't known.
    pub keyboard: String,
    /// Whether every click goes through.
    pub through: bool,
    /// What's wrong with the settings file, while the bar says so.
    pub mistakes: Vec<String>,
    /// Whether there's a newer version.
    pub update: bool,
    /// How much of the wait before a restart or shutdown is left, in percent.
    pub coming: Option<u8>,
    /// What's left of the plan of each account.
    pub limits: Vec<Ring>,
    /// Whether something listens through a microphone, and looks through a camera.
    pub capture: [bool; 2],
    /// What runs in the home section, with the part of the focus.
    pub home: Option<(Pill, Option<Phase>)>,
    /// The pinned icons of the tray, and None while that's off.
    pub tray: Option<Vec<Pin>>,
}

/// An icon of the tray.
#[derive(Clone, Debug, PartialEq)]
pub struct Pin {
    pub key: String,
    pub tip: String,
    /// In the size it's shown in, and as it came.
    pub picture: Option<Arc<Picture>>,
    pub whole: Option<Arc<Picture>>,
}

/// What's only about the bar of one monitor.
#[derive(Clone, Debug, Default)]
pub struct Here {
    /// Whether it's the main one, which has every section.
    pub main: bool,
    /// Its monitor's, from the left as GlazeWM counts them, from 1. 0 while it isn't known.
    pub number: usize,
    pub workspaces: Vec<Workspace>,
    pub hover: Option<Hit>,
    /// What the button went down on, while it's down and the pointer still there.
    pub pressed: Option<Hit>,
    /// Whether the flyout of the tray is open here.
    pub unfolded: bool,
}

impl Here {
    /// The one that shows on this monitor.
    pub fn shown(&self) -> Option<&Workspace> {
        self.workspaces.iter().find(|space| space.is_displayed)
    }

    pub fn on_media(&self) -> bool {
        self.hover.is_some_and(Hit::is_media)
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

/// How long it takes to come and go as a whole.
pub const APPEAR: f64 = 0.15;

enum View {
    Workspaces(Workspaces, Row, Option<PlacedMap>, ContainerVisual),
    /// With what runs beside it, and where that is.
    Clock(Label, Vec<SpriteVisual>, AtHome, ContainerVisual, Signs),
    Media(Media),
    Dial(Dial),
    Limits(Dials),
    Network(Rates),
    Weather(Sky),
    Keyboard(Label),
    Tray(Row),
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
    light: [Option<bool>; MOST_GROUPS],
    /// When each island last got another theme by that.
    shaded: [f64; MOST_GROUPS],
    parts: Vec<Part>,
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
            light: [None; MOST_GROUPS],
            shaded: [f64::NEG_INFINITY; MOST_GROUPS],
            parts: Vec::new(),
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
        let table = self.table();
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
        (self.warning, self.behind) = (None, None);
        self.show(state, here, table)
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
                AdaptiveBy::Bar => 0..MOST_GROUPS,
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
        let (mut other, mut table) = (false, Turntable::default());
        for number in others {
            self.shaded[number] = now;
            // Before the island with the cover goes.
            if !std::mem::replace(&mut other, true) {
                table = self.table();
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
            self.show(state, here, table)
        } else {
            Ok(())
        }
    }

    fn media(&self) -> Option<&Media> {
        self.parts.iter().find_map(|part| {
            if let View::Media(media) = &part.view {
                Some(media)
            } else {
                None
            }
        })
    }

    fn table(&self) -> Turntable {
        self.media().map(Media::table).unwrap_or_default()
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
        island.root.SetOpacity(0.0)?;
        kit.mover
            .ease(&island.root.cast()?, OPACITY, self.opacity(number), 0.2)?;
        self.root.Children()?.InsertAtTop(&island.root)?;
        Ok(island)
    }

    pub fn update(&mut self, state: &State, here: &Here) -> Result<()> {
        let table = self.table();
        self.show(state, here, table)
    }

    fn show(&mut self, state: &State, here: &Here, table: Turntable) -> Result<()> {
        let scale = self.kit.painter.scale;
        let measure = |text: &str, bold| {
            self.kit
                .painter
                .text(text, self.settings.theme.font_size, bold)
                .map(|t| t.width / scale)
        };
        let content = Content {
            workspaces: here
                .workspaces
                .iter()
                .map(|w| Ok((measure(w.label(), w.is_displayed)?, w.is_displayed)))
                .collect::<Result<_>>()?,
            paused: state.paused,
            modes: state
                .modes
                .iter()
                .map(|mode| measure(mode.label(), false))
                .collect::<Result<_>>()?,
            windows: here.shown().map_or(0, |space| space.windows.len()),
            time: measure(&state.clock[0], false)?,
            clock: measure(&clock_text(&state.clock, true), false)?,
            title: state
                .playing
                .as_ref()
                .map(|playing| measure(&playing.title, false))
                .transpose()?,
            progress: state
                .playing
                .as_ref()
                .and_then(|playing| playing.timeline)
                .map_or(Ok(0.0), |line| measure(&line.widest(), false))?,
            network: Rates::width(&self.kit, self.settings.network.units)? / scale,
            volume: state.volume.is_some(),
            tray: state.tray.as_ref().map(Vec::len),
            battery: state.load.battery.is_some(),
            weather: self
                .sky(state)
                .map(|look| {
                    let rem = self.settings.theme.font_size;
                    measure(&look.text, false).map(|text| Sky::width(rem, text))
                })
                .transpose()?,
            keyboard: (!state.keyboard.is_empty())
                .then(|| measure(&self.settings.keyboard.name(&state.keyboard), true))
                .transpose()?,
            limits: state.limits.len(),
            capture: state.capture.iter().filter(|used| **used).count(),
            home: state
                .home
                .as_ref()
                .map(|(pill, _)| {
                    pill::width(&self.kit.painter, self.settings.theme.font_size, pill)
                })
                .transpose()?,
            through: state.through,
            warning: !state.mistakes.is_empty() || state.update,
            tiling: here.shown().map(|_| self.ratio()),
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
            let now = self.places.item(self.parts[index].item);
            if now.is_none_or(|now| now.island != self.parts[index].island) {
                let part = self.parts.remove(index);
                if let Some(island) = &self.islands[part.island] {
                    self.leaving
                        .add(&island.content, part.root.cast()?, &self.kit.mover)?;
                }
            }
        }
        self.show_warning(state)?;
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
                    if let Some(part) = self.part(placed, state, here, table, fresh)? {
                        self.parts.push(part);
                    }
                }
            }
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
        let focused = here.workspaces.iter().any(|workspace| workspace.has_focus);
        let (rgb, alpha) = if focused {
            theme.bg_focused
        } else {
            theme.bg_unfocused
        };
        let parts = match self.settings.bar.gradient {
            Gradient::Top => [1.0, 0.0],
            Gradient::Bottom => [0.0, 1.0],
            Gradient::Solid => [1.0; 2],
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
        let bar = &self.settings.bar;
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
        if bar.background_span == BackgroundSpan::Groups && !bar.attach_sides {
            // A pixel inside the islands' own curves, or its soft edge shows around theirs.
            let radius = self.kit.painter.px(self.settings.radius()) - 1.0;
            let corner = |rounded: bool| {
                let radius = if rounded { radius } else { 0.0 };
                Vector2 {
                    X: radius,
                    Y: radius,
                }
            };
            let free = |edge| !bar.attached || bar.direction != edge;
            let (top, bottom) = (free(Edge::Top), free(Edge::Bottom));
            let inside = |free: bool| if free { 1.0 } else { 0.0 };
            visual.SetClip(&compositor.CreateRectangleClipWithSidesAndRadius(
                1.0,
                inside(top),
                span.width - 1.0,
                self.kit.height - inside(bottom),
                corner(top),
                corner(top),
                corner(bottom),
                corner(bottom),
            )?)?;
        }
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

    /// Whether the clock and the music are one piece here, with both there.
    pub fn is_joined(&self) -> bool {
        let media = self.places.media.as_ref();
        media.is_some_and(|media| media.joined.is_some())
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
        let of = self.places.beside.layout.filter(|_| map).unwrap_or(whole);
        let mut middle = start + of.x + of.width / 2.0;
        let pair = [Item::Clock, Item::Media];
        if self.is_joined()
            && pair.contains(&item)
            && let [Some((one, a)), Some((two, b))] = pair.map(|item| self.start_of(item))
        {
            middle = (a.min(b) + (a + one.span.width).max(b + two.span.width)) / 2.0;
        }
        let (top, bottom) = (place.top + self.window.top, place.bottom + self.window.top);
        Some((placed.island, (top, bottom), middle as i32))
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
        table: Turntable,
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
        if item == Item::Media {
            // Its cover can be behind the clock too.
            parts.InsertAtBottom(&root)?;
        } else {
            parts.InsertAtTop(&root)?;
        }
        let view = match item {
            Item::Workspaces => View::Workspaces(
                Workspaces::new(kit, self.settings.workspaces.style, &root)?,
                Row::new(kit, &root)?,
                None,
                root.clone(),
            ),
            Item::Clock => {
                let dots = self.places.clock.dots.iter();
                let dots = dots.map(|dot| beside::dot(kit, &root, dot.width));
                let pill = kit.mover.compositor.CreateContainerVisual()?;
                root.Children()?.InsertAtTop(&pill)?;
                let dots = dots.collect::<Result<_>>()?;
                View::Clock(
                    Label::new(kit, &root)?,
                    dots,
                    AtHome::new(&pill),
                    pill,
                    Signs::new(&root),
                )
            }
            Item::Weather => View::Weather(Sky::new(kit, &root)?),
            Item::Keyboard => View::Keyboard(Label::new(kit, &root)?),
            Item::Limits => View::Limits(Dials::new(&root)?),
            Item::Network => View::Network(Rates::new(kit, &root, self.settings.network.units)?),
            Item::Tray => View::Tray(Row::new(kit, &root)?),
            Item::Media => match self.media_look(state, here) {
                Some(look) => View::Media(Media::new(kit, &root, look, table, &mut self.leaving)?),
                None => return Ok(None),
            },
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
            View::Workspaces(row, beside, map, root) => {
                let looks = here
                    .workspaces
                    .iter()
                    .zip(&self.places.workspaces)
                    .enumerate()
                    .map(|(index, (workspace, place))| WorkspaceLook {
                        id: workspace.id.clone(),
                        label: workspace.label().to_owned(),
                        place: *place,
                        color: self.kit.theme.workspace(&workspace.name, index),
                        current: workspace.is_displayed,
                        hovered: here.hover == Some(Hit::Workspace(index)),
                        dim: self.settings.workspaces.dim_empty
                            && workspace.windows.is_empty()
                            && !workspace.is_displayed,
                    });
                row.update(&self.kit, looks.collect(), &mut self.leaving)?;
                match self.places.beside.layout.zip(self.map_look(here)) {
                    Some((span, look)) => {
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
                let pieces = self.pieces(state, here);
                beside.update(&self.kit, pieces, &mut self.leaving)
            }
            View::Clock(label, dots, pill, at, signs) => {
                let places = &self.places.clock;
                for (dot, span) in dots.iter().zip(&places.dots) {
                    let x = span.x.round();
                    self.kit.mover.ease(&dot.cast()?, X, x, 0.001)?;
                }
                let text = clock_text(&state.clock, places.date);
                let media = self.places.media.as_ref();
                let joined = media.is_some_and(|media| media.joined.is_some());
                let cover = state.playing.as_ref().is_some_and(|p| p.cover.is_some());
                let covered = joined && cover && self.settings.media.bar_art != BarArt::Off;
                if label.covered(covered) {
                    for (dot, span) in dots.iter().zip(&places.dots) {
                        beside::paint_dot(&self.kit, dot, span.width, covered)?;
                    }
                }
                label.update(&self.kit, &text, places.text.x)?;
                signs.update(&self.kit, state.capture, places.signs, &mut self.leaving)?;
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
                let look = state.home.clone().filter(|_| places.pill.is_some());
                let look = look.map(|(pill, phase)| PillLook {
                    pill,
                    phase,
                    covered,
                    hovered: here.hover == Some(Hit::Item(item)),
                });
                pill.update(&self.kit, look, &mut self.leaving)
            }
            View::Keyboard(label) => {
                let name = self.settings.keyboard.name(&state.keyboard);
                label.write(&self.kit, &name, 0.0, self.kit.theme.keyboard, true)
            }
            View::Tray(row) => {
                let pieces = self.tray_pieces(state, here);
                row.update(&self.kit, pieces, &mut self.leaving)
            }
            View::Limits(dials) => {
                let used = self.settings.limits.count == LimitCount::Used;
                let hovered = here.hover == Some(Hit::Item(item));
                let look = |ring| DialLook::limit(&self.kit.theme, ring, used, hovered);
                dials.update(&self.kit, state.limits.iter().map(look).collect())
            }
            View::Weather(sky) => match self.sky(state) {
                Some(look) => sky.update(&self.kit, look),
                None => Ok(()),
            },
            View::Network(rates) => rates.update(
                &self.kit,
                RatesLook::of(&self.settings, &state.load.network),
            ),
            View::Media(media) => match self.media_look(state, here) {
                Some(look) => media.update(&self.kit, look, &mut self.leaving),
                None => Ok(()),
            },
            View::Dial(dial) => match self.dial_look(item, state, here) {
                Some(look) => dial.update(&self.kit, look),
                None => Ok(()),
            },
        }
    }

    /// The monitor's width over its height.
    fn ratio(&self) -> f32 {
        let height = (self.monitor.bottom - self.monitor.top).max(1);
        (self.monitor.right - self.monitor.left) as f32 / height as f32
    }

    fn map_look(&self, here: &Here) -> Option<MapLook> {
        let space = here.shown()?;
        let on = Spot {
            number: here.number,
            width: f64::from(self.monitor.right - self.monitor.left),
            height: f64::from(self.monitor.bottom - self.monitor.top),
        };
        let size = Size {
            width: on.width,
            height: on.height,
        };
        let place = quartz_core::tiling::Place::Workspace {
            name: space.name.clone(),
            on,
        };
        let hovered = here.hover == Some(Hit::Layout);
        Some(MapLook {
            map: map(
                space,
                &self.settings.tiling.at(&place),
                self.settings.auto_tiling,
                size,
            ),
            ratio: self.ratio(),
            rgb: if hovered {
                self.kit.theme.accent
            } else {
                self.kit.theme.tiling_direction
            },
        })
    }

    /// The windows on the map, where they're drawn or going, on the screen: id, left, top, width, height and how much
    /// each stands out.
    pub fn mapped(&self) -> Vec<(String, [f32; 4], f32)> {
        let Some((_, x)) = self.start_of(Item::Workspaces) else {
            return Vec::new();
        };
        let y = self.window.top as f32 + self.top;
        let map = self.parts.iter().find_map(|part| match &part.view {
            View::Workspaces(_, _, map, _) => map.as_ref(),
            _ => None,
        });
        let drawn = map.into_iter().flat_map(PlacedMap::drawn);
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

    fn sky(&self, state: &State) -> Option<SkyLook> {
        state.weather.map(|now| SkyLook {
            icon: Icon::Weather(now.sky, now.day),
            text: temperature(now.celsius, self.settings.weather.unit),
        })
    }

    fn dial_look(&self, item: Item, state: &State, here: &Here) -> Option<DialLook> {
        if item == Item::Power {
            let pressed = here.pressed == Some(Hit::Item(item));
            return Some(DialLook::power(&self.kit.theme, state.coming, pressed));
        }
        if item == Item::Gear {
            return Some(DialLook::gear(
                &self.kit.theme,
                here.pressed == Some(Hit::Item(item)),
            ));
        }
        DialLook::of(
            item,
            &self.kit.theme,
            &self.settings,
            &state.load,
            state.volume,
            (
                here.hover == Some(Hit::Item(item)),
                here.pressed == Some(Hit::Item(item)),
            ),
        )
    }

    /// The pinned icons, and what opens the flyout with the others, which points to where that is.
    fn tray_pieces(&self, state: &State, here: &Here) -> Vec<Piece> {
        let (theme, places) = (self.kit.theme, &self.places.tray);
        let pins = state.tray.iter().flatten().zip(&places.pins).enumerate();
        let mut pieces: Vec<_> = pins
            .map(|(at, (pin, span))| {
                let picture = pin.picture.clone().map(Face::Picture);
                Piece {
                    key: format!("pin {}", pin.key),
                    span: *span,
                    face: picture.unwrap_or(Face::Sign(Icon::Window, theme.process)),
                    opacity: if here.hover == Some(Hit::Tray(at)) {
                        1.0
                    } else {
                        0.85
                    },
                }
            })
            .collect();
        if let Some(span) = places.more {
            let on = here.unfolded || here.hover == Some(Hit::Item(Item::Tray));
            let up = (self.settings.bar.direction == Edge::Bottom) != here.unfolded;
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

    /// What's drawn of the tray: the key of each, where it is along the screen, how wide, and how much it shows.
    pub fn tray_drawn(&self) -> Vec<(String, [f32; 3])> {
        let part = self.parts.iter().find(|part| part.item == Item::Tray);
        let (Some(View::Tray(row)), Some((_, start))) =
            (part.map(|part| &part.view), self.start_of(Item::Tray))
        else {
            return Vec::new();
        };
        let one = |piece: &Piece| {
            let look = [start + piece.span.x, piece.span.width, piece.opacity];
            (piece.key.clone(), look)
        };
        row.drawn().map(one).collect()
    }

    /// Where a pinned icon of the tray is on the screen.
    pub fn pin_place(&self, at: usize) -> Option<RECT> {
        let (placed, start) = self.start_of(Item::Tray)?;
        let bar = self.box_of(self.places.islands[placed.island]?);
        let span = self.places.tray.pins.get(at)?;
        let left = start + span.x;
        Some(RECT {
            left: left.round() as i32,
            right: (left + span.width).round() as i32,
            top: bar.top + self.window.top,
            bottom: bar.bottom + self.window.top,
        })
    }

    /// What's beside the workspaces.
    fn pieces(&self, state: &State, here: &Here) -> Vec<Piece> {
        let (theme, places) = (self.kit.theme, &self.places.beside);
        let on = |hit: Hit| here.hover == Some(hit);
        let lit = |hit: Hit, rgb| if on(hit) { theme.accent } else { rgb };
        let piece = |key: &str, span: Span, face: Face| Piece {
            key: key.into(),
            span,
            face,
            opacity: 1.0,
        };
        let mut pieces = Vec::new();
        if let Some(span) = places.through {
            let face = Face::Sign(Icon::NoPointer, theme.click_through);
            pieces.push(piece("through", span, face));
        }
        let Some(space) = here.shown() else {
            return pieces;
        };
        if let Some(span) = places.paused {
            pieces.push(piece("paused", span, Face::Sign(Icon::Pause, theme.paused)));
        }
        for (index, (mode, span)) in state.modes.iter().zip(&places.modes).enumerate() {
            let rgb = lit(Hit::Mode(index), theme.text);
            let face = Face::Text(mode.label().into(), rgb, self.kit.rem);
            pieces.push(piece(&format!("mode {}", mode.name), *span, face));
        }
        for (place, index) in self.shown_windows(here).into_iter().enumerate() {
            let window = &space.windows[index];
            let bright = window.has_focus || on(Hit::Window(place));
            let of = Of::Window(window.id.clone(), window.handle);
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
                ..piece(&window.id, places.windows[place], face)
            });
        }
        if let Some(span) = places.more {
            let more = space.windows.len() - places.windows.len();
            let face = Face::Text(format!("+{more}"), theme.text, 0.9 * self.kit.rem);
            pieces.push(piece("more", span, face));
        }
        pieces
    }

    /// Which windows of the shown workspace have a place, in the order of those.
    pub fn shown_windows(&self, here: &Here) -> Vec<usize> {
        let beside = &self.places.beside;
        let slots = beside.windows.len() + usize::from(beside.more.is_some());
        let shown = here.shown().map(|space| space.shown_windows(slots));
        let mut shown = shown.unwrap_or_default();
        shown.truncate(beside.windows.len());
        shown
    }

    /// Whether how far the player is shows, and as numbers.
    pub fn shows_progress(&self, here: &Here) -> (bool, bool) {
        if self.places.media.is_none() {
            return (false, false);
        }
        let modern = matches!(
            self.settings.media.style,
            MediaStyle::Modern | MediaStyle::Off
        );
        let time = match here.hover {
            Some(Hit::Title) => true,
            Some(hit) => modern && hit.is_media(),
            None => false,
        };
        (!modern || time, time)
    }

    /// What's drawn of what runs in the home section.
    pub fn capture(&self) -> [bool; 2] {
        let clock = self.parts.iter().find_map(|part| match &part.view {
            View::Clock(.., signs) => Some(signs.drawn()),
            _ => None,
        });
        clock.unwrap_or_default()
    }

    pub fn pill(&self) -> Option<&PillLook> {
        self.parts.iter().find_map(|part| match &part.view {
            View::Clock(_, _, pill, ..) => pill.drawn(),
            _ => None,
        })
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

    fn media_look(&self, state: &State, here: &Here) -> Option<MediaLook> {
        let (playing, places) = state.playing.as_ref().zip(self.places.media.clone())?;
        let settings = &self.settings.media;
        let (progress, time) = self.shows_progress(here);
        let line = playing.timeline;
        let now = ticks();
        Some(MediaLook {
            title: playing.title.clone(),
            time: line
                .filter(|_| time)
                .map(|line| line.text(now, playing.playing)),
            progress: line.filter(|_| progress).map_or(0.0, |line| {
                (line.position(now, playing.playing) / line.end) as f32
            }),
            cover: playing.cover.clone(),
            style: settings.style,
            art: settings.bar_art,
            icon: state
                .icons
                .get(&Of::Player(playing.app_id.clone()))
                .cloned(),
            playing: playing.playing,
            spin: settings.bar_art_spin && (playing.music || settings.bar_art_spin_all),
            hovered: here.on_media(),
            on: match here.hover {
                Some(Hit::Previous) => Some(0),
                Some(Hit::PlayPause) => Some(1),
                Some(Hit::Next) => Some(2),
                _ => None,
            },
            dance: !settings.live_equalizer,
            places,
            radius: self.kit.painter.px(self.settings.radius()),
        })
    }

    pub fn heights(&self, heights: [f32; BARS]) -> Result<()> {
        self.media().map_or(Ok(()), |media| media.heights(heights))
    }

    pub fn wind(&mut self) -> Result<()> {
        for part in &mut self.parts {
            if let View::Media(media) = &mut part.view {
                media.wind(&self.kit)?;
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
        workspaces: places.workspaces.into_iter().map(whole).collect(),
        rem: places.rem * scale,
        beside: Beside {
            layout: places.beside.layout.map(whole),
            through: places.beside.through.map(whole),
            paused: places.beside.paused.map(whole),
            modes: places.beside.modes.into_iter().map(whole).collect(),
            windows: places.beside.windows.into_iter().map(whole).collect(),
            more: places.beside.more.map(whole),
        },
        clock: ClockPlaces {
            text: whole(places.clock.text),
            date: places.clock.date,
            dots: places.clock.dots.into_iter().map(whole).collect(),
            signs: places.clock.signs.map(whole),
            pill: places.clock.pill.map(whole),
        },
        tray: TrayPlaces {
            pins: places.tray.pins.into_iter().map(whole).collect(),
            more: places.tray.more.map(whole),
        },
        warning: places.warning.map(|(island, span)| (island, whole(span))),
        media: places.media.map(|media| {
            let parts = |parts: MediaParts| MediaParts {
                controls: parts.controls.map(|control| control.map(whole)),
                equalizer: parts.equalizer.map(whole),
                icon: parts.icon.map(whole),
                title: whole(parts.title),
            };
            MediaPlaces {
                ends: media.ends,
                joined: media.joined,
                rest: parts(media.rest),
                hovered: parts(media.hovered),
                shell: media.shell.map(whole),
                cover: whole(media.cover),
            }
        }),
    }
}

/// Like `11:40 PM - Sat. 12/26/2026`.
pub fn clock_text([time, date]: &[String; 2], with_date: bool) -> String {
    if with_date {
        format!("{time} - {date}")
    } else {
        time.clone()
    }
}
