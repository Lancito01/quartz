//! The window that pops up beside the bar. It's the same for every section: it's told what's on it and says what someone
//! wants done. It's made when it opens and gone when it has closed, and nothing of it runs or stays in between.

use crate::{
    access::{self, Access, Node, Page, Wish},
    front::Waiting,
    material, pace,
    parts::{self, Kit, Pictures, Touch, View, Y},
    screens::Screen,
    shell::{self, held},
    tip::Tip,
    typing,
    view::{Glass, Leaving, place as put},
};
use quartz_core::{
    color::Rgb,
    disc,
    flyout::{self, Act, Area, Kind, Look, Move, Part, Role, Sheet},
    panel::Rect,
    presets::Theme,
    settings::{Animations, Backdrop, Edge, Settings, Skin},
    widget::{Click, Nudge},
};
use quartz_gfx::{
    color,
    glass::{self, Island, Material, SHADOW},
    moves::{Mover, OPACITY, Sprung},
    outline::{Point, Shape},
    paint::Painter,
    shapes::Round,
};
use serde_json::{Value, json};
use std::{
    cell::Cell,
    time::{Duration, Instant},
};
use windows::{
    UI::Composition::{
        CompositionObject, ContainerVisual, Desktop::DesktopWindowTarget, SpriteVisual,
    },
    Win32::{
        Foundation::*,
        Graphics::{
            Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute},
            Gdi::{CreateRectRgn, DeleteObject, GetWindowRgn, PtInRegion, RGN_ERROR},
        },
        System::{
            LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId,
            WinRT::Composition::ICompositorDesktopInterop,
        },
        UI::{Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};
use windows_core::{HSTRING, Interface, PCWSTR, Result, h, w};
use windows_numerics::Vector3;

pub const CLASS: PCWSTR = w!("Quartz.Flyout");
/// How far it is from the islands and from the ends of the screen.
const GAP: f32 = SHADOW;
/// How far its shadow reaches, as it's higher up than the bar, and how dark that is in a light theme and a dark one.
const DEPTH: f32 = 26.0;
const DARK: [f32; 2] = [0.14, 0.28];
/// How long it takes to come and to go, in seconds.
const OPEN: f64 = 0.14;
pub const CLOSE: f64 = 0.13;
/// How long a turn of the wheel goes on being about the same thing.
const ROLLS: Duration = Duration::from_millis(600);
/// Between the first part that comes in and the last.
const ROWS: f64 = 0.12;

/// What happened to it, with places from the top left of its window.
#[derive(Clone, Debug)]
pub enum Input {
    Move(i32, i32),
    Leave,
    Down(i32, i32),
    Up(i32, i32),
    /// The second of two, in place of a `Down`.
    Double(i32, i32),
    /// Another button came up.
    Other(Click, i32, i32),
    /// The key for menus.
    Menu,
    Nudge(Nudge),
    Lost,
    Wheel(i32),
    /// A key by its number, and whether Shift is held.
    Key(u16, bool),
    /// Typed.
    Letter(char),
    /// Another window is in front now.
    Away,
    Close,
    /// From a program that works it for someone.
    Wish(String, Wish),
}

/// What it wants done.
#[derive(Debug, PartialEq)]
pub enum Ask {
    /// Whether the focus goes back to where it was.
    Close(bool),
    Do(Act),
    /// The middle button on a part of a widget.
    Middle(Act),
    /// Not `true` while it's still being dragged.
    Set(Act, f32, bool),
    /// The same for a place on a disc.
    Point(Act, f32, f32, bool),
    /// So many pages on, or back, or with 0 to the first.
    Page(i32),
    /// On an icon of a widget, by its key.
    Click(String, Click),
    Nudge(String, Nudge),
    /// The caret goes before this letter of a line that's typed in, or what's selected goes up to there.
    Place(Act, usize, bool),
    /// The word there is selected.
    Word(Act, usize),
    /// The icon that's dragged is here on the sheet, stays there, or goes back.
    Carry(String, (f32, f32)),
    Drop,
    Back,
}

/// What it belongs to: the monitor, and on it the top and bottom of the island and the middle of the section.
#[derive(Clone, Debug, PartialEq)]
pub struct Anchor {
    pub screen: Screen,
    pub island: (i32, i32),
    pub middle: i32,
}

/// Where the cards with a cover are.
fn cards(sheet: &Sheet) -> Vec<Rect> {
    let card = |part: &&Part| matches!(part.look, Look::Backdrop { .. });
    sheet
        .parts
        .iter()
        .filter(card)
        .map(|part| part.rect)
        .collect()
}

/// How it looks, apart from what's on it.
#[derive(Clone, PartialEq)]
struct Style {
    theme: Theme,
    skin: Skin,
    backdrop: Backdrop,
    tint: f32,
    radius: f32,
    rem: f32,
    edge: Edge,
    animations: Animations,
    /// Whether texts turn light or dark by what's behind them, and between which colours.
    adapts: bool,
    inks: Option<(Rgb, Rgb)>,
}

impl Style {
    fn of(settings: &Settings, theme: Theme) -> Self {
        Self {
            theme,
            skin: settings.skin,
            backdrop: settings.glass.backdrop,
            tint: settings.glass.tint,
            radius: settings.theme.radius.min(24.0),
            rem: settings.theme.font_size,
            edge: settings.bar.direction,
            animations: settings.performance.animations,
            adapts: settings.glass.adaptive_text,
            inks: settings.inks(),
        }
    }

    fn glass(&self) -> Option<f32> {
        (self.skin == Skin::Glass).then_some(self.tint)
    }

    fn adapts(&self) -> Option<Glass> {
        let tint = self.glass().filter(|_| self.adapts)?;
        Some(Glass {
            tint: Some(tint),
            live: self.backdrop == Backdrop::Live,
            inks: self.inks,
        })
    }
}

/// How far the pointer goes before what's under it comes along, at 100% scaling.
const FAR: f32 = 4.0;

/// An icon of a widget with the button down on it, or a row.
struct Carried {
    /// Of a part, and of the row that is, with all that goes with it.
    id: String,
    row: Option<String>,
    key: String,
    /// Where on the sheet that was, and where the pointer is by now.
    from: (f32, f32),
    to: (f32, f32),
    /// Once it is: where its middle was then, and how far from that the pointer had it.
    lifted: Option<[(f32, f32); 2]>,
}

impl Carried {
    fn has(&self, part: &Part) -> bool {
        part.id == self.id || self.row.is_some() && part.of == self.row
    }

    /// How far it is from where it was lifted, and where its middle is.
    fn by(&self) -> Option<[(f32, f32); 2]> {
        let [start, grip] = self.lifted?;
        // A row only goes up and down.
        let x = if self.row.is_some() {
            start.0
        } else {
            self.to.0 - grip.0
        };
        let middle = (x, self.to.1 - grip.1);
        Some([(middle.0 - start.0, middle.1 - start.1), middle])
    }
}

/// How far up from the bottom of a film its line is held, in rem.
const LINE: f32 = 2.4;

pub struct Flyout {
    pub kind: Kind,
    pub anchor: Anchor,
    pub window: HWND,
    _target: DesktopWindowTarget,
    /// The window that had the focus.
    pub before: Option<Waiting>,
    /// Since when it's closing.
    pub closed: Option<Instant>,
    kit: Kit,
    style: Style,
    settings: Settings,
    sheet: Sheet,
    /// The body on the screen.
    area: Area,
    everything: ContainerVisual,
    root: ContainerVisual,
    /// What's on it, which scrolls.
    page: ContainerVisual,
    /// Over everything on it, with the icon that's dragged. Only this moves with the pointer.
    hand: ContainerVisual,
    carried: Option<Carried>,
    island: Option<Island>,
    /// Behind the island.
    shadow: Option<SpriteVisual>,
    views: Vec<View>,
    thumb: Option<SpriteVisual>,
    ring: Option<(String, Rect, SpriteVisual)>,
    leaving: Leaving,
    scroll: f32,
    pointer: Option<(f32, f32)>,
    wheel: i32,
    /// When the wheel last scrolled it. A slider that comes under the pointer that way isn't what it's for.
    rolled: Option<Instant>,
    /// What the button went down on, and whether it moves a slider.
    pressed: Option<(String, bool)>,
    /// The line whose text is being selected, and how far that is.
    marking: Option<(String, usize)>,
    /// The film whose line is held.
    scrubbing: Option<String>,
    focus: Option<String>,
    /// Whether the keyboard is used, which is when the focus shows.
    keyed: bool,
    access: Access,
}

impl Drop for Flyout {
    fn drop(&mut self) {
        KEEPS_OFF.set(None);
        unsafe { _ = DestroyWindow(self.window) };
    }
}

thread_local! {
    /// The one that a click doesn't give the focus.
    static KEEPS_OFF: Cell<Option<isize>> = const { Cell::new(None) };
}

impl Flyout {
    /// Has Windows look anew at what's behind its glass.
    pub fn freshen(&self) {
        if self.style.glass().is_some() {
            crate::strip::freshen(self.window);
        }
    }

    /// Opens it with this on it. `keyed` is whether a key did it.
    pub fn new(
        (mover, painter): (&Mover, &Painter),
        settings: &Settings,
        theme: Theme,
        kind: Kind,
        anchor: Anchor,
        (sheet, pictures): (Sheet, Pictures),
        keyed: bool,
        wish: impl Fn(String, Wish) + Send + Sync + 'static,
    ) -> Result<Self> {
        let style = Style::of(settings, theme);
        let area = area_of(&anchor, &style, &sheet);
        let place = around(area, anchor.screen.scale);
        let mut mover = mover.clone();
        mover.animate = style.animations != Animations::None;
        let compositor = &mover.compositor;
        let everything = compositor.CreateContainerVisual()?;
        let window = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP,
                CLASS,
                &HSTRING::from(kind.name()),
                WS_POPUP,
                place.left,
                place.top,
                place.right - place.left,
                place.bottom - place.top,
                None,
                None,
                Some(GetModuleHandleW(None)?.into()),
                None,
            )?
        };
        let target = || -> Result<_> {
            let on = TRUE;
            unsafe {
                DwmSetWindowAttribute(
                    window,
                    DWMWA_USE_HOSTBACKDROPBRUSH,
                    (&raw const on).cast(),
                    size_of_val(&on) as u32,
                )?;
                let target = compositor
                    .cast::<ICompositorDesktopInterop>()?
                    .CreateDesktopWindowTarget(window, true)?;
                target.SetRoot(&everything)?;
                Ok(target)
            }
        };
        let target = target().inspect_err(|_| unsafe { _ = DestroyWindow(window) })?;
        let root = compositor.CreateContainerVisual()?;
        let mut flyout = Self {
            kind,
            window,
            _target: target,
            before: None,
            closed: None,
            kit: Kit {
                painter: painter.at(anchor.screen.scale),
                theme,
                rem: style.rem,
                glass: style.glass(),
                adapts: style.adapts(),
                cards: cards(&sheet),
                pictures,
                mover: mover.clone(),
            },
            anchor,
            settings: settings.clone(),
            focus: sheet.after(None, false).map(|part| part.id.clone()),
            sheet,
            area,
            everything,
            page: root.clone(),
            hand: root.clone(),
            carried: None,
            root,
            island: None,
            shadow: None,
            views: Vec::new(),
            thumb: None,
            ring: None,
            leaving: Leaving::default(),
            scroll: 0.0,
            pointer: None,
            wheel: 0,
            rolled: None,
            pressed: None,
            marking: None,
            scrubbing: None,
            keyed,
            access: Access::new(window, wish),
            style,
        };
        if matches!(kind, Kind::Widget(_)) && kind.leaves_focus() {
            KEEPS_OFF.set(Some(window.0 as isize));
        }
        flyout.build(true)?;
        flyout.come(true)?;
        flyout.tell();
        unsafe { _ = ShowWindow(window, SW_SHOWNOACTIVATE) };
        Ok(flyout)
    }

    /// From the bar, growing a little, or back.
    fn come(&self, on: bool) -> Result<()> {
        let (mover, root) = (&self.kit.mover, &self.root);
        let scale = self.anchor.screen.scale;
        let place = around(self.area, scale);
        let far = 0.7 * self.style.rem * scale;
        let (from, y) = match self.style.edge {
            Edge::Top => (0.0, -far),
            Edge::Bottom => ((place.bottom - place.top) as f32, far),
        };
        root.SetCenterPoint(Vector3 {
            X: (self.anchor.middle - place.left) as f32,
            Y: from,
            Z: 0.0,
        })?;
        let object: CompositionObject = root.cast()?;
        if on {
            root.SetOpacity(0.0)?;
            for (property, from, to) in [
                (h!("Scale.X"), 0.9, 1.0),
                (h!("Scale.Y"), 0.9, 1.0),
                (Y, y, 0.0),
            ] {
                Sprung::new(object.clone(), property, from, mover)?.go(to, mover)?;
            }
            return mover.ease(&object, OPACITY, 1.0, OPEN);
        }
        for (property, to) in [
            (h!("Scale.X"), 0.96),
            (h!("Scale.Y"), 0.96),
            (Y, 0.5 * y),
            (OPACITY, 0.0),
        ] {
            mover.ease(&object, property, to, CLOSE)?;
        }
        Ok(())
    }

    /// How much of the sheet can be seen.
    fn view(&self) -> f32 {
        (self.area[3] - self.area[1]) as f32 / self.kit.painter.scale
    }

    /// Makes all of it, over what was there. The parts come in one after another when it `opens`.
    fn build(&mut self, opens: bool) -> Result<()> {
        let kit = &self.kit;
        let compositor = &kit.mover.compositor;
        let place = around(self.area, kit.painter.scale);
        let (width, height) = (
            (self.area[2] - self.area[0]) as f32,
            (self.area[3] - self.area[1]) as f32,
        );
        let (x, y) = (
            (self.area[0] - place.left) as f32,
            (self.area[1] - place.top) as f32,
        );
        let root = compositor.CreateContainerVisual()?;
        root.SetSize(windows_numerics::Vector2 {
            X: (place.right - place.left) as f32,
            Y: (place.bottom - place.top) as f32,
        })?;
        let shape = self.shape(width);
        let shadow = compositor.CreateSpriteVisual()?;
        let dark = DARK[usize::from(self.style.theme.is_dark())];
        shadow.SetBrush(&glass::shadow(
            &kit.painter,
            &kit.mover,
            shape.radius,
            kit.painter.px(DEPTH),
            dark,
        )?)?;
        put(&shadow.cast()?, 0.0, 0.0, width + 2.0 * x, height + 2.0 * y)?;
        root.Children()?.InsertAtTop(&shadow)?;
        let body = self.material(place)?;
        let island = Island::new(
            &kit.mover,
            &kit.painter,
            body,
            (x, width),
            (y, height),
            shape,
        )?;
        root.Children()?.InsertAtTop(&island.root)?;
        self.page = compositor.CreateContainerVisual()?;
        self.scroll = self.scroll.min((self.sheet.height - self.view()).max(0.0));
        let offset = -kit.painter.px(self.scroll);
        kit.mover.ease(&self.page.cast()?, Y, offset, 0.001)?;
        island.content.Children()?.InsertAtTop(&self.page)?;
        self.hand = compositor.CreateContainerVisual()?;
        self.views.clear();
        let view = self.view();
        for part in &self.sheet.parts {
            let after = opens.then(|| {
                let part = f64::from(part.rect.y / view).clamp(0.0, 1.0);
                0.04 + part * ROWS
            });
            self.views
                .push(View::new(kit, &self.page, part.clone(), after)?);
        }
        self.page.Children()?.InsertAtTop(&self.hand)?;
        self.everything.Children()?.InsertAtTop(&root)?;
        let old = std::mem::replace(&mut self.root, root);
        if self.island.is_some() {
            // At once. Fading the new one in over the old shows their see-through grounds twice, which blinks, and a
            // taller old one sticks out from under it.
            self.everything.Children()?.Remove(&old)?;
        }
        self.island = Some(island);
        self.shadow = Some(shadow);
        (self.ring, self.thumb) = (None, None);
        self.show_thumb()?;
        if self.is_carrying() {
            self.lift()?;
        }
        self.touch()
    }

    fn shape(&self, width: f32) -> Shape {
        let painter = &self.kit.painter;
        let mut shape = Shape::rounded(painter.px(self.style.radius));
        if self.kind == Kind::Approval {
            // Towards the sign, as nobody clicked to open this.
            let wide = painter.px(18.0);
            let room = shape.radius + wide / 2.0;
            let middle = (self.anchor.middle - self.area[0]) as f32;
            shape.point = Some(Point {
                x: middle.clamp(room, (width - room).max(room)).round(),
                wide,
                tall: painter.px(8.0),
                below: self.style.edge == Edge::Bottom,
            });
        }
        shape
    }

    fn material(&self, place: RECT) -> Result<Material> {
        material::of(
            &self.settings,
            &self.style.theme,
            self.style.tint,
            &self.kit.painter,
            (self.anchor.screen.rect, place),
        )
    }

    /// Makes it as big as its area now is, keeping all that's on it: made anew it would blink.
    fn resize(&mut self) -> Result<()> {
        let place = around(self.area, self.kit.painter.scale);
        let (width, height) = (
            (self.area[2] - self.area[0]) as f32,
            (self.area[3] - self.area[1]) as f32,
        );
        let (x, y) = (
            (self.area[0] - place.left) as f32,
            (self.area[1] - place.top) as f32,
        );
        let (shape, body) = (self.shape(width), self.material(place)?);
        self.root.SetSize(windows_numerics::Vector2 {
            X: (place.right - place.left) as f32,
            Y: (place.bottom - place.top) as f32,
        })?;
        if let Some(shadow) = &self.shadow {
            put(&shadow.cast()?, 0.0, 0.0, width + 2.0 * x, height + 2.0 * y)?;
        }
        let mover = &self.kit.mover;
        if let Some(island) = &mut self.island {
            island.resize(mover, &self.kit.painter, body, (width, height), shape)?;
        }
        self.scroll = self.scroll.min((self.sheet.height - self.view()).max(0.0));
        let offset = -self.kit.painter.px(self.scroll);
        self.kit.mover.ease(&self.page.cast()?, Y, offset, 0.001)
    }

    /// Shows this now, in these colours, and beside this.
    pub fn update(
        &mut self,
        settings: &Settings,
        theme: Theme,
        anchor: Anchor,
        (sheet, pictures): (Sheet, Pictures),
    ) -> Result<()> {
        if self.closed.is_some() {
            return Ok(());
        }
        let style = Style::of(settings, theme);
        let area = area_of(&anchor, &style, &sheet);
        let again = area != self.area || style != self.style || anchor.screen != self.anchor.screen;
        if !again && sheet == self.sheet {
            return Ok(());
        }
        // In other colours or on another screen it's simply there anew: fading over, both shadows would show.
        let restyled = style != self.style || anchor.screen != self.anchor.screen;
        self.kit.pictures = pictures;
        // What's under the pointer or the keyboard may be gone.
        let old = std::mem::replace(&mut self.sheet, sheet);
        self.kit.cards = cards(&self.sheet);
        let longer = old.height != self.sheet.height;
        if let Some(id) = &self.focus
            && self.sheet.find(id).is_none_or(|part| part.act.is_none())
        {
            self.focus = self.sheet.after(None, false).map(|part| part.id.clone());
        }
        let gone = |id: &String| self.sheet.find(id).is_none();
        self.pressed.take_if(|(id, _)| gone(id));
        self.marking.take_if(|(id, _)| gone(id));
        self.scrubbing.take_if(|id| gone(id));
        // Its program may end meanwhile.
        if self
            .carried
            .as_ref()
            .is_some_and(|carried| gone(&carried.id))
        {
            self.put_down()?;
        }
        if again {
            self.settings.clone_from(settings);
            (self.style, self.anchor, self.area) = (style, anchor, area);
            self.kit.painter.scale = self.anchor.screen.scale;
            self.kit.theme = theme;
            self.kit.rem = self.style.rem;
            self.kit.glass = self.style.glass();
            self.kit.adapts = self.style.adapts();
            self.kit.mover.animate = self.style.animations != Animations::None;
            let to = around(area, self.anchor.screen.scale);
            unsafe {
                SetWindowPos(
                    self.window,
                    Some(HWND_TOPMOST),
                    to.left,
                    to.top,
                    to.right - to.left,
                    to.bottom - to.top,
                    SWP_NOACTIVATE,
                )?
            };
            if restyled {
                self.everything.Children()?.Remove(&self.root)?;
                self.island = None;
                self.build(false)?;
            } else {
                self.resize()?;
                self.change(old)?;
            }
        } else {
            self.change(old)?;
        }
        if longer || again {
            if let Some((thumb, island)) = self.thumb.take().zip(self.island.as_ref()) {
                island.content.Children()?.Remove(&thumb)?;
            }
            self.scroll_to(self.scroll)?;
            self.show_thumb()?;
            if self.keyed {
                // It may have moved out of sight.
                self.focus_on(self.focus.clone())?;
            }
        }
        self.tell();
        Ok(())
    }

    fn change(&mut self, old: Sheet) -> Result<()> {
        let mut before = std::mem::take(&mut self.views);
        let kit = &self.kit;
        let sliding = self.pressed.as_ref().filter(|(_, slides)| *slides);
        let is_icon = |part: &&Part| matches!(part.look, Look::Icon { .. }) || part.of.is_some();
        let fixed = |sheet: &Sheet| -> Vec<String> {
            let fixed = sheet.parts.iter().filter(|part| !is_icon(part));
            fixed.map(|part| part.id.clone()).collect()
        };
        let same = fixed(&old) == fixed(&self.sheet);
        let held = self.carried.as_ref().filter(|one| one.lifted.is_some());
        for part in &self.sheet.parts {
            let at = before.iter().position(|view| view.part.id == part.id);
            let view = at.map(|at| before.remove(at));
            self.views.push(match view {
                Some(mut view) if held.is_some_and(|held| held.has(part)) => {
                    view.stay(kit, part.clone())?;
                    view
                }
                Some(mut view) if view.part.is_like(part) => {
                    let now = sliding.is_some_and(|(id, _)| *id == part.id);
                    view.go(kit, part.clone(), now)?;
                    view
                }
                view => {
                    let new = View::new(kit, &self.page, part.clone(), None)?;
                    if let Some(view) = view {
                        if same {
                            new.follow(&view, &self.page)?;
                        }
                        // The ground of something fading over a new one would be there twice.
                        if matches!(view.part.look, Look::Tile { .. }) {
                            view.remove(&self.page)?;
                        } else {
                            view.leave(&self.page, &mut self.leaving, &kit.mover)?;
                        }
                    }
                    new
                }
            });
        }
        for view in before {
            view.leave(&self.page, &mut self.leaving, &kit.mover)?;
        }
        // They stay in the order they came in, which new ones among them would leave wrong. Icons are over all others, and so are
        // rows.
        if !same {
            let there = |view: &&View| held.is_none_or(|held| !held.has(&view.part));
            for icons in [false, true] {
                let these = self
                    .views
                    .iter()
                    .filter(|view| is_icon(&&view.part) == icons);
                for view in these.filter(there) {
                    view.raise(&self.page)?;
                }
            }
        }
        let all = self.page.Children()?;
        all.Remove(&self.hand)?;
        all.InsertAtTop(&self.hand)?;
        let turned = (self.sheet.turned - old.turned).signum();
        if turned != 0 {
            for view in self.views.iter_mut().filter(|view| view.part.slides) {
                view.slide(kit, turned as f32)?;
            }
        }
        self.touch()
    }

    /// Shows where the pointer and the keyboard are.
    fn touch(&mut self) -> Result<()> {
        let hover = self.hit().map(|part| part.id.clone());
        let pressed = self.pressed.as_ref().map(|(id, _)| id);
        for view in &mut self.views {
            let id = &view.part.id;
            let touch = Touch {
                hover: hover.as_ref() == Some(id) && pressed.is_none_or(|on| on == id),
                pressed: pressed == Some(id),
                focus: self.keyed && self.focus.as_ref() == Some(id),
            };
            view.touch(&self.kit, touch)?;
        }
        let wanted = self.focus.as_ref().filter(|_| self.keyed);
        let wanted = wanted.and_then(|id| self.sheet.find(id));
        let there = self.ring.as_ref().map(|(id, rect, _)| (id, *rect));
        if there != wanted.map(|part| (&part.id, part.rect)) {
            if let Some((.., ring)) = self.ring.take() {
                self.leaving
                    .add(&self.page, ring.cast()?, &self.kit.mover)?;
            }
            if let Some(part) = wanted {
                let ring = self.kit.ring(&self.page, part)?;
                self.ring = Some((part.id.clone(), part.rect, ring));
            }
        }
        Ok(())
    }

    /// Says how much there is and which of it shows, if it's not all of it.
    fn show_thumb(&mut self) -> Result<()> {
        let (view, whole) = (self.view(), self.sheet.height);
        let Some(island) = self.island.as_ref().filter(|_| whole > view + 0.5) else {
            return Ok(());
        };
        const AROUND: f32 = 8.0;
        let kit = &self.kit;
        let track = view - 2.0 * AROUND;
        let tall = (track * view / whole).max(24.0);
        let y = AROUND + (track - tall) * self.scroll / (whole - view);
        let visual = match &self.thumb {
            Some(visual) => visual,
            None => {
                let rect = Rect::new(self.sheet.width - 7.0, y, 3.0, tall);
                let px = |length: f32| kit.painter.px(length);
                let (at, size) = ((px(rect.x), px(y)), (px(rect.width), px(tall)));
                let grey = color(kit.theme.text, 0.35);
                let round = Round::new(&kit.mover, &island.content, at, size, px(2.0), grey)?;
                self.thumb.insert(round.visual)
            }
        };
        kit.mover.ease(&visual.cast()?, Y, kit.painter.px(y), 0.15)
    }

    /// For another page on the same flyout.
    pub fn to_top(&mut self) -> Result<()> {
        self.scroll_to(0.0)
    }

    fn scroll_to(&mut self, scroll: f32) -> Result<()> {
        let scroll = scroll.clamp(0.0, (self.sheet.height - self.view()).max(0.0));
        if scroll == self.scroll {
            return Ok(());
        }
        self.scroll = scroll;
        let y = -self.kit.painter.px(scroll);
        self.kit.mover.ease(&self.page.cast()?, Y, y, 0.15)?;
        self.show_thumb()?;
        self.touch()?;
        self.tell();
        Ok(())
    }

    /// A place in the window, on the sheet.
    fn on_sheet(&self, x: i32, y: i32) -> (f32, f32) {
        let scale = self.kit.painter.scale;
        let place = around(self.area, scale);
        (
            (x - (self.area[0] - place.left)) as f32 / scale,
            (y - (self.area[1] - place.top)) as f32 / scale + self.scroll,
        )
    }

    /// Whether the pointer is where the wheel turns the pages.
    fn on_pages(&self) -> bool {
        self.pointer
            .zip(self.sheet.pages)
            .is_some_and(|((x, y), pages)| pages.contains(x, y))
    }

    /// Whether keys turn the pages. Something to type in or to slide has its own use for them.
    fn turns_pages(&self) -> bool {
        let on = self.focus.as_ref().and_then(|id| self.sheet.find(id));
        self.sheet.pages.is_some()
            && on.is_none_or(|part| {
                !matches!(part.role, Role::Slider(_) | Role::Disc(_) | Role::Edit(_))
            })
    }

    fn hit(&self) -> Option<&Part> {
        self.pointer.and_then(|(x, y)| self.sheet.hit(x, y))
    }

    /// Whether an icon goes with the pointer, which nothing else changes for then.
    pub fn is_carrying(&self) -> bool {
        let mut carried = self.carried.iter();
        carried.any(|carried| carried.lifted.is_some())
    }

    pub fn sheet(&self) -> &Sheet {
        &self.sheet
    }

    /// Takes the icon off the sheet and into the hand.
    fn lift(&mut self) -> Result<()> {
        let Some(carried) = &mut self.carried else {
            return Ok(());
        };
        let mut views = self.views.iter();
        let Some(view) = views.find(|view| view.part.id == carried.id) else {
            return Ok(());
        };
        let rect = view.part.rect;
        let middle = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        let from = carried.from;
        let grip = carried
            .lifted
            .map_or((from.0 - middle.0, from.1 - middle.1), |[_, grip]| grip);
        carried.lifted = Some([middle, grip]);
        for view in &self.views {
            if carried.has(&view.part) {
                view.hand_over(&self.page, &self.hand)?;
            }
        }
        self.move_hand().map(|_| ())
    }

    /// To the pointer, and gives where the middle of the icon is then.
    fn move_hand(&self) -> Result<Option<(f32, f32)>> {
        let Some([by, middle]) = self.carried.as_ref().and_then(Carried::by) else {
            return Ok(None);
        };
        let kit = &self.kit;
        self.hand.SetOffset(Vector3 {
            X: kit.painter.px(by.0),
            Y: kit.painter.px(by.1),
            Z: 0.0,
        })?;
        let [left, top, ..] = self.on_screen(Rect::new(middle.0, middle.1, 0.0, 0.0));
        let row = self.carried.as_ref().is_some_and(|one| one.row.is_some());
        pace::held(if row { top } else { left } as f32);
        Ok(Some(middle))
    }

    /// Moves only what's held.
    fn carry(&mut self, to: (f32, f32)) -> Result<Option<Ask>> {
        let Some(carried) = &mut self.carried else {
            return Ok(None);
        };
        carried.to = to;
        let far = (to.0 - carried.from.0).hypot(to.1 - carried.from.1);
        if carried.lifted.is_none() && far < FAR {
            return Ok(None);
        }
        let key = carried.key.clone();
        if carried.lifted.is_none() {
            self.lift()?;
        }
        Ok(self.move_hand()?.map(|at| Ask::Carry(key, at)))
    }

    /// Lets go of it. It goes from there to its place with the next sheet.
    fn put_down(&mut self) -> Result<bool> {
        let Some(carried) = self.carried.take() else {
            return Ok(false);
        };
        let Some([by, _]) = carried.by() else {
            return Ok(false);
        };
        for view in &mut self.views {
            if carried.has(&view.part) {
                view.put_down(&self.kit, (&self.hand, &self.page), by)?;
            }
        }
        Ok(true)
    }

    /// The value of a slider with its handle here.
    fn value_at(&self, part: &Part, x: f32) -> Option<f32> {
        let slide = part.slide()?;
        let inset = parts::inset(part, self.style.rem);
        let at = (x - part.rect.x - inset) / (part.rect.width - 2.0 * inset);
        Some(at.clamp(0.0, 1.0) * slide.end)
    }

    pub fn input(&mut self, input: Input) -> Result<Option<Ask>> {
        if self.closed.is_some() {
            return Ok(None);
        }
        let ask = match input {
            Input::Move(x, y) => {
                let at = self.on_sheet(x, y);
                self.pointer = Some(at);
                if self.is_carrying() {
                    self.scroll_held(self.near_an_end(at.1))?;
                    return self.carry(self.on_sheet(x, y));
                }
                if let Some(id) = &self.scrubbing {
                    self.scrub(id, at.0, false)?;
                    return Ok(None);
                }
                if let Some((id, before)) = self.marking.clone() {
                    let letter = self.letter_at(&id, at.0);
                    let Some(letter) = letter.filter(|letter| *letter != before) else {
                        return Ok(None);
                    };
                    let act = self.sheet.find(&id).and_then(|part| part.act.clone());
                    self.marking = Some((id, letter));
                    return Ok(act.map(|act| Ask::Place(act, letter, true)));
                }
                let ask = self.carry(at)?;
                ask.or_else(|| self.drag(false))
            }
            Input::Double(x, y) => {
                self.pointer = Some(self.on_sheet(x, y));
                if let Some((act, letter)) = self.letter_hit() {
                    return Ok(Some(Ask::Word(act, letter)));
                }
                match self.icon_hit() {
                    Some(key) => return Ok(Some(Ask::Click(key, Click::Double))),
                    None => return self.input(Input::Down(x, y)),
                }
            }
            Input::Other(click, x, y) => {
                self.pointer = Some(self.on_sheet(x, y));
                // A widget's parts may have something for the middle button.
                let own = self.hit().and_then(|part| match &part.act {
                    Some(act @ Act::Widget(_))
                        if click == Click::Middle && icon_key(part).is_none() =>
                    {
                        Some(act.clone())
                    }
                    _ => None,
                });
                own.map(Ask::Middle)
                    .or_else(|| self.icon_hit().map(|key| Ask::Click(key, click)))
            }
            Input::Menu => self.icon_focused().map(|key| Ask::Click(key, Click::Menu)),
            Input::Nudge(way) => {
                self.keyed = true;
                let row = self.focused().and_then(|part| part.of.clone());
                let key = self.icon_focused().or(row);
                key.map(|key| Ask::Nudge(key, way))
            }
            Input::Leave => {
                self.pointer = None;
                None
            }
            Input::Down(x, y) => {
                let at = self.on_sheet(x, y);
                let width = self.sheet.width;
                let view = self.scroll..self.scroll + self.view();
                if !(0.0..width).contains(&at.0) || !view.contains(&at.1) {
                    // Only the shadow is there.
                    return Ok(Some(Ask::Close(true)));
                }
                self.pointer = Some(at);
                self.keyed = false;
                if let Some(id) = self.line_at(at) {
                    self.scrub(&id, at.0, false)?;
                    self.scrubbing = Some(id);
                    return Ok(None);
                }
                let hit = self.hit().map(|part| (part.id.clone(), part.drags()));
                if let Some((id, _)) = &hit {
                    self.focus = Some(id.clone());
                }
                if let Some(view) = hit
                    .as_ref()
                    .and_then(|(id, _)| self.views.iter().find(|view| view.part.id == *id))
                {
                    view.flash(&self.kit, &self.page, at, &mut self.leaving)?;
                }
                self.pressed = hit;
                if let Some((act, letter)) = self.letter_hit() {
                    self.marking = self.focus.clone().map(|id| (id, letter));
                    return Ok(Some(Ask::Place(act, letter, held(VK_SHIFT))));
                }
                let icon = self
                    .hit()
                    .and_then(|part| Some((part.id.clone(), None, icon_key(part)?)));
                let row = self
                    .hit()
                    .filter(|part| matches!(part.look, Look::Row { .. }));
                let row =
                    row.and_then(|part| Some((part.id.clone(), part.of.clone(), part.of.clone()?)));
                self.carried = icon.or(row).map(|(id, row, key)| Carried {
                    id,
                    row,
                    key,
                    from: at,
                    to: at,
                    lifted: None,
                });
                self.drag(false)
            }
            Input::Up(x, y) => {
                let at = self.on_sheet(x, y);
                self.pointer = Some(at);
                if let Some(id) = self.scrubbing.take() {
                    self.scrub(&id, at.0, true)?;
                    return Ok(None);
                }
                if self.marking.take().is_some() {
                    self.pressed = None;
                    return Ok(None);
                }
                if self.put_down()? {
                    self.pressed = None;
                    self.touch()?;
                    return Ok(Some(Ask::Drop));
                }
                let icon = self.icon_hit();
                let hit = self.hit().map(|part| (&part.id, part.act.clone()));
                let pressed = self.pressed.as_ref();
                let same = hit.filter(|(id, _)| pressed == Some(&((*id).clone(), false)));
                let act = same.and_then(|(_, act)| act).map(|act| match icon {
                    // The keyboard asks for something else.
                    Some(key) => Ask::Click(key, Click::Left),
                    None => Ask::Do(act),
                });
                let act = act.or_else(|| self.drag(true));
                self.pressed = None;
                act
            }
            Input::Lost if self.is_carrying() => return self.back(),
            Input::Key(27, _) if self.is_carrying() => return self.back(),
            Input::Lost => {
                if let (Some(id), Some((x, _))) = (self.scrubbing.take(), self.pointer) {
                    self.scrub(&id, x, true)?;
                }
                (self.carried, self.marking) = (None, None);
                let act = self.drag(true);
                self.pressed = None;
                act
            }
            // One of a long list goes further than there is to see.
            Input::Wheel(delta) if self.is_carrying() => {
                self.scroll_held(-delta as f32 / WHEEL_DELTA as f32 * 60.0)?;
                return match self.carried.as_ref().map(|carried| carried.to) {
                    Some(to) => self.carry(to),
                    None => Ok(None),
                };
            }
            Input::Wheel(delta) => {
                self.wheel += delta;
                let steps = self.wheel / WHEEL_DELTA as i32;
                self.wheel %= WHEEL_DELTA as i32;
                // The wheel turns the pages, unless it takes scrolling to see one.
                if self.on_pages() && self.sheet.height <= self.view() + 0.5 {
                    return Ok((steps != 0).then_some(Ask::Page(-steps)));
                }
                let rolls = self.rolled.is_some_and(|at| at.elapsed() < ROLLS);
                let on = self.hit().filter(|part| part.slide().is_some() && !rolls);
                // Someone scrolling over a player doesn't want to be somewhere else in the song, for one.
                let on = on.filter(|part| part.slide().is_some_and(|slide| !slide.still));
                match on.and_then(|part| part.slide().zip(part.act.clone())) {
                    Some((slide, act)) if steps != 0 => {
                        let value = slide.value + steps as f32 * slide.page;
                        Some(Ask::Set(act, value.clamp(0.0, slide.end), true))
                    }
                    Some(_) => None,
                    None => {
                        self.rolled = Some(Instant::now());
                        let by = delta as f32 / WHEEL_DELTA as f32 * 60.0;
                        self.scroll_to(self.scroll - by)?;
                        None
                    }
                }
            }
            Input::Key(key, _) if self.turns_pages() && flyout::turns(key).is_some() => {
                flyout::turns(key).map(Ask::Page)
            }
            // With nothing on it to go to, the arrows scroll.
            Input::Key(key, _)
                if self.sheet.after(None, false).is_none()
                    && flyout::scrolls(key, self.view()).is_some() =>
            {
                if let Some(by) = flyout::scrolls(key, self.view()) {
                    self.scroll_to(self.scroll + by)?;
                }
                None
            }
            Input::Key(key, shift) => {
                let on = self.focus.as_ref().and_then(|id| self.sheet.find(id));
                let Some(does) = flyout::key(on, key, shift) else {
                    return Ok(None);
                };
                let act = on.and_then(|part| part.act.clone());
                // The first key only shows where the focus is already.
                let first = !std::mem::replace(&mut self.keyed, true);
                match does {
                    Move::Close => return Ok(Some(Ask::Close(true))),
                    Move::Next | Move::Before if first && on.is_some() => None,
                    Move::Next | Move::Before => {
                        let back = does == Move::Before;
                        let next = self.sheet.after(self.focus.as_deref(), back);
                        self.focus_on(next.map(|part| part.id.clone()))?;
                        None
                    }
                    Move::Use => act.map(Ask::Do),
                    Move::To(value) => act.map(|act| Ask::Set(act, value, true)),
                    Move::At(x, y) => act.map(|act| Ask::Point(act, x, y, true)),
                }
            }
            // Whoever has something to type in takes them before.
            Input::Letter(_) => None,
            Input::Away => return Ok(Some(Ask::Close(false))),
            Input::Close => return Ok(Some(Ask::Close(true))),
            Input::Wish(id, wish) => {
                let act = self.sheet.find(&id).and_then(|part| part.act.clone());
                match (act, wish) {
                    (Some(act), Wish::Press) => Some(Ask::Do(act)),
                    (Some(act), Wish::Set(value)) => Some(Ask::Set(act, value, true)),
                    (Some(_), Wish::Write(_)) => None,
                    (Some(_), Wish::Focus) => {
                        self.keyed = true;
                        self.focus_on(Some(id))?;
                        None
                    }
                    (None, _) => None,
                }
            }
        };
        self.touch()?;
        self.tell();
        Ok(ask)
    }

    /// The icon goes back to where it was.
    fn back(&mut self) -> Result<Option<Ask>> {
        self.put_down()?;
        self.pressed = None;
        self.touch()?;
        Ok(Some(Ask::Back))
    }

    /// How much further it should go while something is held here, close to the top or the bottom of what's seen.
    fn near_an_end(&self, y: f32) -> f32 {
        let (near, y) = (1.6 * self.style.rem, y - self.scroll);
        let over = (near - y).max(0.0) - (y - self.view() + near).max(0.0);
        if self.carried.as_ref().is_some_and(|one| one.row.is_some()) {
            -0.35 * over.clamp(-near, near)
        } else {
            0.0
        }
    }

    /// Scrolls at once, with what's held staying where it is on the screen.
    fn scroll_held(&mut self, by: f32) -> Result<()> {
        let most = (self.sheet.height - self.view()).max(0.0);
        let to = (self.scroll + by).clamp(0.0, most);
        let by = std::mem::replace(&mut self.scroll, to) - to;
        if by == 0.0 {
            return Ok(());
        }
        let y = -self.kit.painter.px(to);
        self.kit.mover.ease(&self.page.cast()?, Y, y, 0.001)?;
        if let Some(at) = &mut self.pointer {
            at.1 -= by;
        }
        if let Some(carried) = &mut self.carried {
            carried.to.1 -= by;
        }
        self.show_thumb()
    }

    fn letter_at(&self, id: &str, x: f32) -> Option<usize> {
        let view = self.views.iter().find(|view| view.part.id == id)?;
        view.letter_at(&self.kit, x - view.part.rect.x)
    }

    /// The letter under the pointer of a line that's typed in.
    fn letter_hit(&self) -> Option<(Act, usize)> {
        let part = self.hit()?;
        let letter = self.letter_at(&part.id, self.pointer?.0)?;
        Some((part.act.clone()?, letter))
    }

    /// What the keyboard is on.
    pub fn focused(&self) -> Option<&Part> {
        self.sheet.find(self.focus.as_ref()?)
    }

    /// The part the pointer is on.
    pub fn hovered(&self) -> Option<&str> {
        self.hit().map(|part| part.id.as_str())
    }

    /// The keyboard goes to this part, which is there or comes with the next sheet.
    pub fn go_to(&mut self, id: &str) -> Result<()> {
        self.focus_on(Some(id.into()))
    }

    /// Whether it takes the pointer there on the screen.
    pub fn has(&self, x: i32, y: i32) -> bool {
        let [left, top, right, bottom] = self.area;
        (left..right).contains(&x) && (top..bottom).contains(&y)
    }

    /// Where the caret is in the window, from the left, the top and how high, in screen pixels.
    pub fn caret(&self) -> Option<((f32, f32), f32)> {
        let mut views = self.views.iter();
        let (x, view) = views.find_map(|view| Some((view.caret(&self.kit)?, view)))?;
        let (rect, scale) = (view.part.rect, self.kit.painter.scale);
        let place = around(self.area, scale);
        let left = (self.area[0] - place.left) as f32 + (rect.x + x) * scale;
        let top = (self.area[1] - place.top) as f32 + (rect.y - self.scroll) * scale;
        let high = rect.height * scale;
        Some(((left, top + 0.2 * high), 0.7 * high))
    }

    fn icon_hit(&self) -> Option<String> {
        self.hit().and_then(icon_key)
    }

    fn icon_focused(&self) -> Option<String> {
        self.sheet.find(self.focus.as_ref()?).and_then(icon_key)
    }

    /// The key of the icon that this part is, if it's one.
    pub fn icon_of(&self, id: &str) -> Option<String> {
        self.sheet.find(id).and_then(icon_key)
    }

    /// Where an icon is on the screen.
    pub fn icon_place(&self, key: &str) -> Option<RECT> {
        let part = self
            .sheet
            .parts
            .iter()
            .find(|part| icon_key(part).as_deref() == Some(key))?;
        let [x, y, width, height] = self.on_screen(part.rect).map(|n| n.round() as i32);
        Some(RECT {
            left: x,
            top: y,
            right: x + width,
            bottom: y + height,
        })
    }

    fn focus_on(&mut self, id: Option<String>) -> Result<()> {
        self.focus = id;
        let part = self.focus.as_ref().and_then(|id| self.sheet.find(id));
        match part.map(|part| part.rect) {
            Some(rect) => self.scroll_to(self.sheet.reveal(rect, self.scroll, self.view())),
            None => Ok(()),
        }
    }

    /// The film whose line along the bottom is here.
    fn line_at(&self, (x, y): (f32, f32)) -> Option<String> {
        let line = |part: &&Part| {
            let lined = matches!(&part.look, Look::Film(film) if !film.line.is_empty());
            let top = part.rect.bottom() - LINE * self.style.rem;
            lined
                && (part.rect.x..part.rect.end()).contains(&x)
                && (top..part.rect.bottom()).contains(&y)
        };
        self.sheet
            .parts
            .iter()
            .find(line)
            .map(|part| part.id.clone())
    }

    fn scrub(&self, id: &str, x: f32, let_go: bool) -> Result<()> {
        let view = self.views.iter().find(|view| view.part.id == id);
        view.map_or(Ok(()), |view| {
            view.scrub(&self.kit, x - view.part.rect.x, let_go)
        })
    }

    /// Moves the slider that's held to the pointer, for good if it's `done`.
    fn drag(&self, done: bool) -> Option<Ask> {
        let (id, _) = self.pressed.as_ref().filter(|(_, slides)| *slides)?;
        let (part, (x, y)) = self.sheet.find(id).zip(self.pointer)?;
        let act = part.act.clone()?;
        if matches!(part.role, Role::Disc(_)) {
            let (x, y) = disc::place(part.rect, (x, y));
            return Some(Ask::Point(act, x, y, done));
        }
        let value = self.value_at(part, x)?;
        Some(Ask::Set(act, value, done))
    }

    /// Whether it's the one everything goes to.
    pub fn is_open(&self) -> bool {
        self.closed.is_none()
    }

    /// Lets it fade, for it to be dropped after `CLOSE`.
    pub fn close(&mut self) -> Result<()> {
        self.closed = Some(Instant::now());
        self.access.show(Page::default());
        self.come(false)
    }

    /// What a tip would say about the part the pointer or the keyboard is on, which that is, and where.
    pub fn tip(&self) -> Option<(&str, &str, RECT)> {
        if self.is_carrying() {
            return None;
        }
        let focus = self.focus.as_ref().filter(|_| self.keyed);
        let part = self.hit().or_else(|| self.sheet.find(focus?))?;
        let [x, y, width, height] = self.on_screen(part.rect).map(|n| n.round() as i32);
        let place = RECT {
            left: x,
            top: y,
            right: x + width,
            bottom: y + height,
        };
        Some((&part.id, part.tip()?, place))
    }

    pub fn show_tip(&self, class: PCWSTR, text: String, place: RECT) -> Result<Tip> {
        let middle = (place.left + place.right) / 2;
        let kit = &self.kit;
        let at = (self.anchor.screen.rect, place, middle);
        Tip::new(class, &kit.mover, &kit.painter, &kit.theme, text, at)
    }

    pub fn leaving(&self) -> usize {
        self.leaving.len()
    }

    pub fn clean(&mut self) {
        self.leaving.clean(self.kit.mover.now());
    }

    /// A place on the sheet, on the screen.
    fn on_screen(&self, rect: Rect) -> [f64; 4] {
        let scale = self.kit.painter.scale;
        let x = self.area[0] as f32 + rect.x * scale;
        let y = self.area[1] as f32 + (rect.y - self.scroll) * scale;
        [x, y, rect.width * scale, rect.height * scale].map(f64::from)
    }

    fn tell(&self) {
        let nodes = self.sheet.parts.iter().filter(|p| p.role != Role::None);
        let whole = Rect::new(0.0, self.scroll, self.sheet.width, self.view());
        self.access.show(Page {
            title: self.kind.name().into(),
            place: self.on_screen(whole),
            nodes: nodes
                .map(|part| Node {
                    id: part.id.clone(),
                    name: part.name.clone(),
                    role: part.role.clone(),
                    place: self.on_screen(part.rect),
                    off: false,
                })
                .collect(),
            focus: self.focus.clone(),
        });
    }

    pub fn report(&self) -> Value {
        let parts = self.sheet.parts.iter().filter(|p| p.role != Role::None);
        let parts = parts.map(|part| {
            let value = match &part.role {
                Role::Toggle(on) | Role::Choice(on) => json!(on),
                Role::Slider(slide) => json!(slide.value),
                Role::Disc(spot) => json!(spot.at),
                _ => Value::Null,
            };
            let place = self.on_screen(part.rect).map(|n| n.round() as i32);
            let text = match &part.look {
                flyout::Look::Text { text, .. }
                | flyout::Look::Number { text, .. }
                | flyout::Look::Mark { text, .. } => json!(text),
                _ => Value::Null,
            };
            json!({"id": part.id, "name": part.name, "value": value, "text": text, "place": place})
        });
        let window = around(self.area, self.kit.painter.scale);
        json!({
            "kind": self.kind.name(),
            "pointer": self.pointer.map(|(x, y)| [x, y]),
            "handle": self.window.0 as isize,
            "monitor": self.anchor.screen.name,
            "window": [window.left, window.top, window.right - window.left, window.bottom - window.top],
            "place": [self.area[0], self.area[1], self.area[2] - self.area[0], self.area[3] - self.area[1]],
            "theme": self.style.theme.name,
            "focus": self.focus,
            "keyed": self.keyed,
            "scroll": self.scroll,
            "scrolls": self.sheet.height > self.view() + 0.5,
            "parts": parts.collect::<Vec<_>>(),
            "carried": self.carried.as_ref().filter(|one| one.lifted.is_some()).map(|one| &one.key),
        })
    }
}

fn icon_key(part: &Part) -> Option<String> {
    match (&part.look, &part.act) {
        (Look::Icon { .. }, Some(Act::Widget(key))) => Some(key.clone()),
        _ => None,
    }
}

fn area_of(anchor: &Anchor, style: &Style, sheet: &Sheet) -> Area {
    let Anchor {
        screen,
        island,
        middle,
    } = anchor;
    let px = |length: f32| (length * screen.scale).round() as i32;
    let work = [
        screen.work.left,
        screen.work.top,
        screen.work.right,
        screen.work.bottom,
    ];
    let size = (px(sheet.width), px(sheet.height));
    flyout::place(work, *island, style.edge, *middle, size, px(GAP))
}

/// The window for a body there, with room for its shadow.
fn around([left, top, right, bottom]: Area, scale: f32) -> RECT {
    let room = (DEPTH * scale).round() as i32;
    RECT {
        left: left - room,
        top: top - room,
        right: right + room,
        bottom: bottom + room,
    }
}

/// Whether an island of ours is there, which a flyout only ever has its shadow over.
fn on_bar(x: i32, y: i32) -> bool {
    let mut bar = None;
    unsafe {
        while let Ok(window) = FindWindowExW(None, bar, shell::INPUT, None) {
            bar = Some(window);
            let mut rect = RECT::default();
            // One of another copy of the program can't be handed anything.
            if GetWindowThreadProcessId(window, None) != GetCurrentThreadId()
                || !IsWindowVisible(window).as_bool()
                || GetWindowRect(window, &mut rect).is_err()
            {
                continue;
            }
            let islands = CreateRectRgn(0, 0, 0, 0);
            let there = GetWindowRgn(window, islands) != RGN_ERROR
                && PtInRegion(islands, x - rect.left, y - rect.top).as_bool();
            _ = DeleteObject(islands.into());
            if there {
                return true;
            }
        }
    }
    false
}

/// What an arrow does with Ctrl.
fn nudge(key: u16) -> Option<Nudge> {
    Some(match VIRTUAL_KEY(key) {
        VK_LEFT => Nudge::Back,
        VK_RIGHT => Nudge::On,
        VK_UP => Nudge::Pin,
        VK_DOWN => Nudge::Unpin,
        _ => return None,
    })
}

pub extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let (x, y) = (
        (lparam.0 & 0xffff) as i16 as i32,
        ((lparam.0 >> 16) & 0xffff) as i16 as i32,
    );
    let note = |input| shell::note_flyout(window, input);
    match message {
        WM_GETOBJECT => {
            if let Some(answer) = access::answer(window, wparam, lparam) {
                return answer;
            }
            return unsafe { DefWindowProcW(window, message, wparam, lparam) };
        }
        // It has the focus only while someone types there, or if a key opened it.
        WM_MOUSEACTIVATE if KEEPS_OFF.get() == Some(window.0 as isize) => {
            return LRESULT(MA_NOACTIVATE as isize);
        }
        // The bar is under the shadow, and still takes its clicks.
        WM_NCHITTEST if on_bar(x, y) => return LRESULT(HTTRANSPARENT as isize),
        WM_ACTIVATE if wparam.0 as u32 & 0xffff == WA_INACTIVE => note(Input::Away),
        WM_MOUSEMOVE => {
            shell::track(window);
            note(Input::Move(x, y));
        }
        WM_MOUSELEAVE => note(Input::Leave),
        WM_LBUTTONDOWN => {
            unsafe { SetCapture(window) };
            note(Input::Down(x, y));
        }
        WM_LBUTTONDBLCLK => {
            unsafe { SetCapture(window) };
            note(Input::Double(x, y));
        }
        WM_RBUTTONUP => note(Input::Other(Click::Right, x, y)),
        WM_MBUTTONUP => note(Input::Other(Click::Middle, x, y)),
        // By keyboard. That of the right button says where.
        WM_CONTEXTMENU if lparam.0 == -1 => note(Input::Menu),
        WM_LBUTTONUP => {
            note(Input::Up(x, y));
            unsafe { _ = ReleaseCapture() };
        }
        WM_CAPTURECHANGED => note(Input::Lost),
        WM_MOUSEWHEEL => note(Input::Wheel(i32::from((wparam.0 >> 16) as i16))),
        // Held down, they aren't used again and again, which would confirm what takes a second click.
        WM_KEYDOWN
            if lparam.0 & (1 << 30) != 0
                && [VK_RETURN, VK_SPACE].contains(&VIRTUAL_KEY(wparam.0 as u16)) => {}
        WM_KEYDOWN if held(VK_CONTROL) && nudge(wparam.0 as u16).is_some() => {
            nudge(wparam.0 as u16)
                .into_iter()
                .for_each(|way| note(Input::Nudge(way)))
        }
        WM_KEYDOWN => note(Input::Key(wparam.0 as u16, held(VK_SHIFT))),
        WM_CHAR => {
            if let Some(letter) = typing::letter(wparam.0) {
                note(Input::Letter(letter));
            }
        }
        WM_CLOSE => note(Input::Close),
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}
