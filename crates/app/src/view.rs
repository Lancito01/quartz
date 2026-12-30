//! The parts on the islands. Each keeps what it shows, and only touches the compositor for what's different.

use quartz_core::widget::Symbol;
use quartz_core::{
    color::{Rgb, is_steady},
    flyout::Ink,
    layout::Span,
    presets::Theme,
    tabs::Style,
};
use quartz_gfx::{
    color, effects,
    moves::{Mover, OPACITY, Sprung, X},
    paint::{Icon, Painter},
};
use windows::UI::Composition::{
    CompositionBorderMode, CompositionBrush, CompositionColorBrush, CompositionPropertySet,
    Compositor, ContainerVisual, SpriteVisual, Visual, VisualCollection,
};
use windows_core::{Interface, Result, h};
use windows_numerics::{Vector2, Vector3};

/// What the parts need to draw themselves.
pub struct Kit {
    pub mover: Mover,
    pub painter: Painter,
    pub theme: Theme,
    /// The height of the bar, in screen pixels.
    pub height: f32,
    /// The font size, which everything is sized by, in screen pixels.
    pub rem: f32,
    /// Whether things move by themselves, and not only when someone does something.
    pub ambient: bool,
    /// The tint of the glass, if it's that. Anything can be behind the bar's own text then.
    pub glass: Option<f32>,
    /// Whether that shows the windows behind, and not only the wallpaper.
    pub live: bool,
    /// Whether texts turn light or dark by what's behind them.
    pub adapts: bool,
    /// The palette's own dark and light text, where it has both. Those are what texts turn between.
    pub inks: Option<(Rgb, Rgb)>,
}

impl Kit {
    /// A brush that shows `shape` in whichever of a dark and a light colour reads over what's behind it. The compositor looks
    /// at that itself, so it's right at every moment, over a turning cover or a window that moves behind the glass. For
    /// what's `covered` that takes a copy of the screen and a blur for each shape at every frame. Over live glass it's
    /// worked out from what the glass itself is made of, which costs next to nothing. Enough of a tint needs neither, and
    /// on solid islands it's `shape` itself.
    pub fn readable(&self, shape: &CompositionBrush, covered: bool) -> Result<CompositionBrush> {
        // Over a cover nothing of the theme's can be counted on.
        if !self.adapts && !covered {
            return Ok(shape.clone());
        }
        self.adapted(shape, covered)
    }

    /// The same whether that's been turned off or not, as the music's is.
    pub fn adapted(&self, shape: &CompositionBrush, covered: bool) -> Result<CompositionBrush> {
        let glass = Glass {
            tint: self.glass,
            live: self.live,
            inks: self.inks,
        };
        let scale = self.painter.scale;
        glass.adapted((&self.mover.compositor, scale), &self.theme, shape, covered)
    }
}

/// What's behind something drawn, as far as turning its colour by that goes.
#[derive(Clone, Copy)]
pub struct Glass {
    /// The tint, if it's glass.
    pub tint: Option<f32>,
    /// Whether it shows the windows behind, and not only the wallpaper.
    pub live: bool,
    pub inks: Option<(Rgb, Rgb)>,
}

impl Glass {
    /// `shape` in whichever of a dark and a light colour reads there. See `Kit::readable`.
    pub fn adapted(
        &self,
        (compositor, scale): (&Compositor, f32),
        theme: &Theme,
        shape: &CompositionBrush,
        covered: bool,
    ) -> Result<CompositionBrush> {
        if !covered && self.tint.is_none() {
            return Ok(shape.clone());
        }
        let (black, white) = (Rgb(0), Rgb(0xffffff));
        let (dark, light) = self.inks.unwrap_or_else(|| {
            if theme.is_dark() {
                (theme.bg.mix(black, 0.6), theme.text.mix(white, 0.5))
            } else {
                (theme.text.mix(black, 0.5), white)
            }
        });
        if !covered && self.tint.is_some_and(|tint| is_steady(theme, tint)) {
            let ink = if theme.is_dark() { light } else { dark };
            let brush = compositor.CreateMaskBrush()?;
            brush.SetSource(&compositor.CreateColorBrushWithColor(color(ink, 1.0))?)?;
            brush.SetMask(shape)?;
            return brush.cast();
        }
        let (behind, soft) = match self.tint.filter(|_| self.live && !covered) {
            Some(tint) => {
                let glass = effects::live(effects::input("behind")?)?;
                let behind = compositor.CreateHostBackdropBrush()?;
                (behind, effects::tinted(glass, theme.bg, tint)?)
            }
            None => {
                let there = effects::over(effects::fill(theme.bg)?, effects::input("behind")?)?;
                let soft = effects::blur(there, 1.5 * scale)?;
                (compositor.CreateBackdropBrush()?, soft)
            }
        };
        let effect = effects::mask(
            effects::readable(soft, dark, light)?,
            effects::input("shape")?,
        )?;
        let inputs = [("behind", &behind.cast()?), ("shape", shape)];
        effects::brush(compositor, &effect, &inputs)?.cast()
    }
}

/// What's drawn of more than one brush, shown in the ink a text has there.
pub struct Mirror {
    visual: SpriteVisual,
    drawn: CompositionBrush,
    music: bool,
}

impl Mirror {
    pub fn covered(&self, kit: &Kit, covered: bool) -> Result<()> {
        let brush = if self.music {
            kit.adapted(&self.drawn, covered)?
        } else {
            kit.readable(&self.drawn, covered)?
        };
        self.visual.SetBrush(&brush)
    }

    pub fn visual(&self) -> &SpriteVisual {
        &self.visual
    }
}

impl Kit {
    /// Where to draw what's to be in the ink of a text, `width` by `height` and shown in `into`. Without glass that's
    /// `into` itself, as everything keeps its own colour there.
    pub fn mirror(
        &self,
        into: &ContainerVisual,
        width: f32,
        height: f32,
        music: bool,
    ) -> Result<(ContainerVisual, Option<Mirror>)> {
        if self.glass.is_none() || !(music || self.adapts) {
            return Ok((into.clone(), None));
        }
        let compositor = &self.mover.compositor;
        let size = Vector2 {
            X: width,
            Y: height,
        };
        let holder = compositor.CreateContainerVisual()?;
        holder.SetSize(size)?;
        // It's in no tree to take that from, and what's curved would have steps at its edges.
        holder.SetBorderMode(CompositionBorderMode::Soft)?;
        let surface = compositor.CreateVisualSurface()?;
        surface.SetSourceVisual(&holder)?;
        surface.SetSourceSize(size)?;
        let drawn = compositor.CreateSurfaceBrushWithSurface(&surface)?;
        let visual = compositor.CreateSpriteVisual()?;
        visual.SetSize(size)?;
        into.Children()?.InsertAtTop(&visual)?;
        let mirror = Mirror {
            visual,
            drawn: drawn.cast()?,
            music,
        };
        mirror.covered(self, false)?;
        Ok((holder, Some(mirror)))
    }
}

pub const FADE: f64 = 0.2;

pub fn place(visual: &Visual, x: f32, y: f32, width: f32, height: f32) -> Result<()> {
    visual.SetOffset(Vector3 { X: x, Y: y, Z: 0.0 })?;
    visual.SetSize(Vector2 {
        X: width,
        Y: height,
    })
}

/// Visuals that are fading out, to be taken away once they have.
#[derive(Default)]
pub struct Leaving(Vec<(f64, VisualCollection, Visual)>);

impl Leaving {
    pub fn add(&mut self, from: &ContainerVisual, visual: Visual, mover: &Mover) -> Result<()> {
        self.add_in(FADE, from, visual, mover)
    }

    pub fn add_in(
        &mut self,
        seconds: f64,
        from: &ContainerVisual,
        visual: Visual,
        mover: &Mover,
    ) -> Result<()> {
        if mover.at_once {
            return from.Children()?.Remove(&visual);
        }
        mover.ease(&visual.cast()?, OPACITY, 0.0, seconds)?;
        self.0
            .push((mover.now() + FADE + 0.05, from.Children()?, visual));
        Ok(())
    }

    /// Takes something away later that's being covered, without fading it, so that nothing shows through meanwhile.
    pub fn cover(&mut self, from: &ContainerVisual, visual: Visual, mover: &Mover) -> Result<()> {
        if mover.at_once {
            return from.Children()?.Remove(&visual);
        }
        self.stay(FADE, from, visual, mover)
    }

    /// Takes something away once it's over by itself, after this many seconds.
    pub fn stay(
        &mut self,
        seconds: f64,
        from: &ContainerVisual,
        visual: Visual,
        mover: &Mover,
    ) -> Result<()> {
        self.0
            .push((mover.now() + seconds + 0.05, from.Children()?, visual));
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn clean(&mut self, now: f64) {
        self.0.retain(|(until, from, visual)| {
            let stays = *until > now;
            if !stays {
                _ = from.Remove(visual);
            }
            stays
        });
    }
}

pub fn arrive(visual: &Visual, mover: &Mover) -> Result<()> {
    visual.SetOpacity(0.0)?;
    mover.ease(&visual.cast()?, OPACITY, 1.0, FADE)
}

/// A shape with round ends whose size is on springs, in the middle of its parent's height.
struct Pill {
    visual: SpriteVisual,
    brush: CompositionColorBrush,
    color: Rgb,
    width: Sprung,
    height: Sprung,
}

impl Pill {
    fn new(kit: &Kit, width: f32, height: f32, rgb: Rgb, radius: Option<f32>) -> Result<Self> {
        let compositor = &kit.mover.compositor;
        let visual = compositor.CreateSpriteVisual()?;
        let brush = compositor.CreateColorBrushWithColor(color(rgb, 1.0))?;
        visual.SetBrush(&brush)?;
        let shape = compositor.CreateRoundedRectangleGeometry()?;
        visual.SetClip(&compositor.CreateGeometricClipWithGeometry(&shape)?)?;
        let size: CompositionPropertySet = compositor.CreatePropertySet()?;
        size.InsertScalar(h!("W"), width)?;
        size.InsertScalar(h!("H"), height)?;
        let to = [(h!("s"), &size.cast()?)];
        let (object, shape) = (visual.cast()?, shape.cast()?);
        let bind =
            |object, property, expression: &str| kit.mover.bind(object, property, expression, &to);
        bind(&object, h!("Size"), "Vector2(s.W, s.H)")?;
        bind(
            &object,
            h!("Offset.Y"),
            &format!("({:.1} - s.H) / 2", kit.height),
        )?;
        bind(&shape, h!("Size"), "Vector2(s.W, s.H)")?;
        let corner = radius.map_or("s.H / 2".into(), |radius| {
            format!("Min({radius:.1}, s.H / 2)")
        });
        bind(
            &shape,
            h!("CornerRadius"),
            &format!("Vector2({corner}, {corner})"),
        )?;
        let width = Sprung::new(size.cast()?, h!("W"), width, &kit.mover)?;
        let height = Sprung::new(size.cast()?, h!("H"), height, &kit.mover)?;
        Ok(Self {
            visual,
            brush,
            color: rgb,
            width,
            height,
        })
    }

    fn paint(&mut self, rgb: Rgb) -> Result<()> {
        if rgb != self.color {
            self.color = rgb;
            self.brush.SetColor(color(rgb, 1.0))?;
        }
        Ok(())
    }
}

/// How one tab should look.
#[derive(Clone, Debug, PartialEq)]
pub struct TabLook {
    pub key: String,
    pub label: String,
    pub place: Span,
    pub color: Rgb,
    pub current: bool,
    pub hovered: bool,
    pub dim: bool,
}

struct TabView {
    look: TabLook,
    root: ContainerVisual,
    x: Sprung,
    /// The middle of its place, which the shape and the name are around.
    middle: Sprung,
    pill: Pill,
    label: SpriteVisual,
    label_width: f32,
}

/// A row of tabs, in any of neosoft's four styles.
pub struct Tabs {
    root: ContainerVisual,
    style: Style,
    views: Vec<TabView>,
    /// The ring of `keys` and the bead of `track`.
    marker: Option<(Pill, Sprung)>,
    /// The inside of the ring.
    hole: Option<(Pill, Sprung)>,
    groove: Option<Pill>,
}

impl Tabs {
    pub fn new(kit: &Kit, style: Style, into: &ContainerVisual) -> Result<Self> {
        let root = kit.mover.compositor.CreateContainerVisual()?;
        into.Children()?.InsertAtTop(&root)?;
        Ok(Self {
            root,
            style,
            views: Vec::new(),
            marker: None,
            hole: None,
            groove: None,
        })
    }

    pub fn style(&self) -> Style {
        self.style
    }

    /// Size and colour of the shape, and the name's colour if it shows.
    fn shape(&self, kit: &Kit, look: &TabLook) -> (f32, f32, Rgb, Option<Rgb>) {
        let (bg, tall) = (
            kit.theme.bg,
            kit.painter.px(1.7 * kit.rem / kit.painter.scale),
        );
        let tint = |part| bg.mix(look.color, part);
        let width = look.place.width;
        match self.style {
            Style::Keys => (
                width,
                tall,
                tint(if look.hovered { 0.34 } else { 0.24 }),
                Some(look.color),
            ),
            Style::Track => {
                // The bead lies under the current one, whose own shape is nothing.
                let rgb = kit.theme.surface().mix(
                    look.color,
                    if look.hovered && !look.current {
                        0.16
                    } else {
                        0.0
                    },
                );
                let shown = if look.hovered && !look.current {
                    tall
                } else {
                    0.0
                };
                (
                    width,
                    shown,
                    rgb,
                    Some(if look.current { bg } else { look.color }),
                )
            }
            Style::String if look.current => (width, tall, look.color, Some(bg)),
            Style::String if look.hovered => (0.0, 0.0, look.color, Some(look.color)),
            Style::String => (0.65 * kit.rem, 0.65 * kit.rem, look.color, None),
            Style::Solid if look.current => (width, tall, look.color, Some(bg)),
            Style::Solid => (
                width,
                tall,
                tint(if look.hovered { 0.32 } else { 0.2 }),
                Some(look.color),
            ),
        }
    }

    pub fn update(&mut self, kit: &Kit, looks: Vec<TabLook>, leaving: &mut Leaving) -> Result<()> {
        let mover = &kit.mover;
        self.mark(kit, &looks)?;
        let mut before = std::mem::take(&mut self.views);
        for look in looks {
            let view = match before.iter().position(|view| view.look.key == look.key) {
                Some(index) => {
                    let mut view = before.swap_remove(index);
                    if view.look != look {
                        self.change(kit, &mut view, look)?;
                    }
                    view
                }
                None => self.create(kit, look)?,
            };
            self.views.push(view);
        }
        for gone in before {
            leaving.add(&self.root, gone.root.cast()?, mover)?;
        }
        Ok(())
    }

    fn create(&self, kit: &Kit, look: TabLook) -> Result<TabView> {
        let mover = &kit.mover;
        let compositor = &mover.compositor;
        let root = compositor.CreateContainerVisual()?;
        root.SetSize(Vector2 {
            X: 0.0,
            Y: kit.height,
        })?;
        let (width, height, rgb, name) = self.shape(kit, &look);
        let radius = (self.style == Style::Keys).then_some(0.8 * kit.rem);
        let pill = Pill::new(kit, width, height, rgb, radius)?;
        let set = compositor.CreatePropertySet()?;
        set.InsertScalar(h!("Middle"), look.place.width / 2.0)?;
        mover.bind(
            &pill.visual.cast()?,
            X,
            "p.Middle - this.Target.Size.X / 2",
            &[(h!("p"), &set.cast()?)],
        )?;
        let label = compositor.CreateSpriteVisual()?;
        mover.bind(
            &label.cast()?,
            X,
            "Floor(p.Middle - this.Target.Size.X / 2 + 0.5)",
            &[(h!("p"), &set.cast()?)],
        )?;
        root.Children()?.InsertAtTop(&pill.visual)?;
        root.Children()?.InsertAtTop(&label)?;
        self.root.Children()?.InsertAtTop(&root)?;

        let mut view = TabView {
            x: Sprung::new(root.cast()?, X, look.place.x, mover)?,
            middle: Sprung::new(set.cast()?, h!("Middle"), look.place.width / 2.0, mover)?,
            look,
            root,
            pill,
            label,
            label_width: 0.0,
        };
        Self::name(kit, &mut view, name)?;
        view.root.SetOpacity(0.0)?;
        mover.ease(
            &view.root.cast()?,
            OPACITY,
            if view.look.dim { 0.55 } else { 1.0 },
            FADE,
        )?;
        Ok(view)
    }

    fn change(&self, kit: &Kit, view: &mut TabView, look: TabLook) -> Result<()> {
        let mover = &kit.mover;
        let (width, height, rgb, name) = self.shape(kit, &look);
        let (_, _, _, name_before) = self.shape(kit, &view.look);
        let before = std::mem::replace(&mut view.look, look);
        view.x.go(view.look.place.x, mover)?;
        view.middle.go(view.look.place.width / 2.0, mover)?;
        view.pill.width.go(width, mover)?;
        view.pill.height.go(height, mover)?;
        view.pill.paint(rgb)?;
        if name != name_before
            || before.label != view.look.label
            || before.current != view.look.current
        {
            Self::name(kit, view, name)?;
        }
        if before.dim != view.look.dim {
            mover.ease(
                &view.root.cast()?,
                OPACITY,
                if view.look.dim { 0.55 } else { 1.0 },
                FADE,
            )?;
        }
        Ok(())
    }

    fn name(kit: &Kit, view: &mut TabView, rgb: Option<Rgb>) -> Result<()> {
        if let Some(rgb) = rgb {
            let text = kit.painter.text(
                &view.look.label,
                kit.rem / kit.painter.scale,
                view.look.current,
            )?;
            view.label.SetBrush(&kit.painter.text_brush(&text, rgb)?)?;
            view.label.SetSize(Vector2 {
                X: text.width,
                Y: text.height,
            })?;
            let y = ((kit.height - text.height) / 2.0).round();
            kit.mover
                .ease(&view.label.cast()?, h!("Offset.Y"), y, 0.001)?;
            view.label_width = text.width;
        }
        kit.mover.ease(
            &view.label.cast()?,
            OPACITY,
            if rgb.is_some() { 1.0 } else { 0.0 },
            FADE,
        )
    }

    /// The ring or bead at the current one, and the groove under all of them.
    fn mark(&mut self, kit: &Kit, looks: &[TabLook]) -> Result<()> {
        let mover = &kit.mover;
        let (Some(first), Some(last)) = (looks.first(), looks.last()) else {
            return Ok(());
        };
        if self.style == Style::Track {
            let (x, width) = (
                first.place.x - 0.15 * kit.rem,
                last.place.end() - first.place.x + 0.3 * kit.rem,
            );
            match &mut self.groove {
                Some(groove) => groove.width.go(width, mover)?,
                None => {
                    let groove = Pill::new(kit, width, 2.0 * kit.rem, kit.theme.surface(), None)?;
                    mover.ease(&groove.visual.cast()?, X, x, 0.001)?;
                    self.root.Children()?.InsertAtBottom(&groove.visual)?;
                    self.groove = Some(groove);
                }
            }
        }
        let Some(current) = looks.iter().find(|look| look.current) else {
            return Ok(());
        };
        let ring = 0.22 * kit.rem;
        let line = kit.painter.px(0.125 * kit.rem / kit.painter.scale).max(1.0);
        let (out, height, radius) = match self.style {
            Style::Keys => (ring, 2.15 * kit.rem, Some(kit.rem)),
            Style::Track => (0.0, 1.7 * kit.rem, None),
            _ => return Ok(()),
        };
        let put = |slot: &mut Option<(Pill, Sprung)>,
                   out: f32,
                   height: f32,
                   rgb: Rgb,
                   radius: Option<f32>|
         -> Result<()> {
            let (x, width) = (current.place.x - out, current.place.width + 2.0 * out);
            if let Some((pill, at)) = slot {
                at.go(x, mover)?;
                pill.width.go(width, mover)?;
                return pill.paint(rgb);
            }
            let pill = Pill::new(kit, width, height, rgb, radius)?;
            let at = Sprung::new(pill.visual.cast()?, X, x, mover)?;
            match &self.groove {
                Some(groove) => self
                    .root
                    .Children()?
                    .InsertAbove(&pill.visual, &groove.visual)?,
                None => self.root.Children()?.InsertAtTop(&pill.visual)?,
            }
            *slot = Some((pill, at));
            Ok(())
        };
        put(&mut self.marker, out, height, current.color, radius)?;
        if self.style == Style::Keys {
            put(
                &mut self.hole,
                out - line,
                height - 2.0 * line,
                kit.theme.bg,
                radius.map(|r| r - line),
            )?;
        }
        Ok(())
    }
}

/// One line of text.
pub struct Label {
    visual: SpriteVisual,
    shown: String,
    /// Whether a cover is behind it.
    covered: bool,
}

impl Label {
    pub fn new(kit: &Kit, into: &ContainerVisual) -> Result<Self> {
        let visual = kit.mover.compositor.CreateSpriteVisual()?;
        into.Children()?.InsertAtTop(&visual)?;
        Ok(Self {
            visual,
            shown: String::new(),
            covered: false,
        })
    }

    /// Whether it's to be read over a cover, as of the next time it's written. Gives whether that's different.
    pub fn covered(&mut self, covered: bool) -> bool {
        let other = covered != self.covered;
        if other {
            self.covered = covered;
            self.shown.clear();
        }
        other
    }

    pub fn update(&mut self, kit: &Kit, text: &str, x: f32) -> Result<()> {
        self.write(kit, text, x, kit.theme.text, false)
    }

    /// In a colour of the theme. Over glass it's whatever can be read there.
    pub fn write(&mut self, kit: &Kit, text: &str, x: f32, rgb: Rgb, bold: bool) -> Result<()> {
        if text != self.shown {
            let laid = kit.painter.text(text, kit.rem / kit.painter.scale, bold)?;
            let brush = kit.painter.text_brush(&laid, rgb)?;
            self.visual.SetBrush(&kit.readable(&brush, self.covered)?)?;
            place(
                &self.visual.cast()?,
                x.round(),
                ((kit.height - laid.height) / 2.0).round(),
                laid.width,
                laid.height,
            )?;
            text.clone_into(&mut self.shown);
        }
        Ok(())
    }
}

/// What a widget's picture is drawn as.
pub fn symbol(of: Symbol) -> Icon {
    match of {
        Symbol::Sky(sky, day) => Icon::Weather(sky, day),
        Symbol::Up => Icon::Up,
        Symbol::Down => Icon::Down,
        Symbol::Spark => Icon::Spark,
        Symbol::Prompt => Icon::Prompt,
        Symbol::Gauge => Icon::Gauge,
        Symbol::Speaker(waves) => Icon::Volume(waves),
        Symbol::SpeakerOff => Icon::Muted,
        Symbol::Charging => Icon::Charging,
        Symbol::NoPointer => Icon::NoPointer,
        Symbol::Pause => Icon::Pause,
        Symbol::Microphone => Icon::Microphone,
        Symbol::Camera => Icon::Camera,
        Symbol::Timer => Icon::Timer,
        Symbol::Clock => Icon::Clock,
        Symbol::Cup => Icon::Cup,
        Symbol::Target => Icon::Target,
    }
}

/// A picture and a few words beside it.
pub struct Tag {
    icon: SpriteVisual,
    look: Option<TagLook>,
    label: Label,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TagLook {
    pub icon: Icon,
    pub text: String,
    pub ink: Ink,
}

impl Tag {
    const ICON: f32 = 1.6;
    const GAP: f32 = 0.35;

    /// How wide it is with a text of this width, all at one scaling.
    pub fn width(rem: f32, text: f32) -> f32 {
        (Self::ICON + Self::GAP) * rem + text
    }

    pub fn new(kit: &Kit, into: &ContainerVisual) -> Result<Self> {
        let icon = kit.mover.compositor.CreateSpriteVisual()?;
        into.Children()?.InsertAtTop(&icon)?;
        Ok(Self {
            icon,
            look: None,
            label: Label::new(kit, into)?,
        })
    }

    pub fn update(&mut self, kit: &Kit, look: TagLook) -> Result<()> {
        let color = look.ink.of(&kit.theme);
        if self.look.as_ref().map(|look| (look.icon, look.ink)) != Some((look.icon, look.ink)) {
            let size = (Self::ICON * kit.rem).round();
            let surface = kit.painter.surface(size, size, |canvas| {
                canvas.icon(look.icon, 0.0, 0.0, size, color)
            })?;
            let brush: CompositionBrush = kit.painter.brush(&surface)?.cast()?;
            self.icon.SetBrush(&kit.readable(&brush, false)?)?;
            let y = ((kit.height - size) / 2.0).round();
            place(&self.icon.cast()?, 0.0, y, size, size)?;
        }
        let x = Self::width(kit.rem, 0.0);
        self.label.write(kit, &look.text, x, color, false)?;
        self.look = Some(look);
        Ok(())
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use quartz_core::{presets::PRESETS, widget::Sky as Kind};
    use windows::{
        UI::Composition::Compositor,
        Win32::System::WinRT::{
            CreateDispatcherQueueController, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
            DispatcherQueueOptions,
        },
    };

    /// Runs something with the first themes, in turns on glass and not. Nothing of it is on the screen.
    pub fn with_kits(themes: usize, run: impl Fn(&Kit, &ContainerVisual, &mut Leaving)) {
        let options = DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_NONE,
        };
        let _queue = unsafe { CreateDispatcherQueueController(options) }.unwrap();
        let mover = Mover::new(Compositor::new().unwrap());
        let root = mover.compositor.CreateContainerVisual().unwrap();
        let mut leaving = Leaving::default();
        let glass = [false, true].into_iter().cycle();
        for (theme, glass) in PRESETS.iter().take(themes).zip(glass) {
            let kit = Kit {
                mover: mover.clone(),
                painter: Painter::new(&mover.compositor, 1.25).unwrap(),
                theme: *theme,
                height: 50.0,
                rem: 17.5,
                ambient: true,
                glass: glass.then_some(0.25),
                live: glass,
                adapts: true,
                inks: None,
            };
            run(&kit, &root, &mut leaving);
            // As the program does after every message. Thousands of visuals left there take seconds to drop.
            leaving.clean(f64::MAX);
            root.Children().unwrap().RemoveAll().unwrap();
        }
    }

    /// Everything a part can look like is built and changed here, so that the tests on the screen don't have to.
    #[test]
    fn parts_change_between_all_their_looks() {
        with_kits(PRESETS.len(), |kit, root, leaving| {
            for style in Style::ALL {
                let mut row = Tabs::new(kit, *style, root).unwrap();
                for (names, current) in [
                    (&["1", "3"][..], 1),
                    (&["1", "2", "web"], 0),
                    (&["2"], 0),
                    (&[], 0),
                ] {
                    let looks = names.iter().enumerate().map(|(index, name)| TabLook {
                        key: (*name).into(),
                        label: (*name).into(),
                        place: Span {
                            x: 40.0 * index as f32,
                            width: 35.0,
                        },
                        color: kit.theme.ws[index],
                        current: index == current,
                        hovered: index == 1,
                        dim: index == 2,
                    });
                    row.update(kit, looks.collect(), leaving).unwrap();
                    assert_eq!(row.views.len(), names.len());
                }
            }
            let mut tag = Tag::new(kit, root).unwrap();
            for kind in [
                Kind::Clear,
                Kind::Cloudy,
                Kind::LightRain,
                Kind::HeavyRain,
                Kind::Snow,
                Kind::Thunder,
            ] {
                for day in [true, false] {
                    let look = TagLook {
                        icon: Icon::Weather(kind, day),
                        text: format!("{day}"),
                        ink: Ink::Sky,
                    };
                    tag.update(kit, look).unwrap();
                }
            }
        });
    }
}
