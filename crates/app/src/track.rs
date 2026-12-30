//! What's playing: the cover, bars that move with the sound, the controls, and the title or how far it is.

use crate::view::{FADE, Kit, Leaving, Mirror, arrive, place};
use quartz_core::{
    color::Rgb,
    equalizer::BARS,
    layout::{Span, TrackParts, TrackPlaces, cover_stops, joined_stops},
    track::{Cover, Style},
    turntable::Turntable,
};
use quartz_gfx::{
    color, effects,
    moves::{self, OPACITY, Sprung, X},
    paint::{Icon, Text},
    shapes::{Ring, Round},
};
use quartz_platform::{icons, image::Picture};
use std::sync::Arc;
use windows::UI::{
    Color,
    Composition::{
        AnimationDirection, AnimationIterationBehavior, CompositionBrush, CompositionStretch,
        CompositionSurfaceBrush, ContainerVisual, SpriteVisual,
    },
};
use windows_core::{Interface, Result, h};
use windows_numerics::Vector2;

/// How a section with what's playing should look.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackLook {
    /// Whose this is.
    pub player: String,
    pub title: String,
    /// How far it is, while that's in place of the title.
    pub time: Option<String>,
    /// From 0 to 1, for styles that show it.
    pub progress: f32,
    pub cover: Option<Arc<Picture>>,
    pub style: Style,
    pub art: Cover,
    /// The icon of the player, once that's known, and what there is instead for one without.
    pub icon: Option<icons::Icon>,
    pub sign: Icon,
    pub playing: bool,
    pub spin: bool,
    pub hovered: bool,
    /// The control under the pointer: back, play or next.
    pub on: Option<usize>,
    /// The bars dance by themselves, as they don't follow the sound.
    pub dance: bool,
    pub places: TrackPlaces,
    /// Of the corners of the bar, which its cover has too.
    pub radius: f32,
}

impl TrackLook {
    fn parts(&self) -> &TrackParts {
        self.places.parts(self.hovered)
    }
}

struct Disc {
    visual: SpriteVisual,
    picture: CompositionSurfaceBrush,
}

struct Title {
    window: ContainerVisual,
    x: Sprung,
    brush: CompositionSurfaceBrush,
    width: f32,
}

struct Control {
    visual: SpriteVisual,
    x: Sprung,
    size: f32,
}

/// The pill or capsule behind the controls.
struct Shell {
    ground: Round,
    /// What fills the capsule, as wide as it and moved into view, for its end to stay round.
    fill: Option<Round>,
    /// The bead under the pointer in the pill, and whether it shows.
    bead: Option<(Round, bool)>,
}

pub struct Track {
    root: ContainerVisual,
    look: TrackLook,
    disc: Option<Disc>,
    table: Turntable,
    shell: Option<Shell>,
    bars: Vec<SpriteVisual>,
    /// What the bars are in.
    row: (ContainerVisual, Sprung),
    /// The width of a bar and its full height.
    bar_size: (f32, f32),
    mirror: Option<Mirror>,
    controls: [Control; 3],
    /// Around play, in styles that show the progress there.
    ring: Option<(Ring, Sprung)>,
    icon: (SpriteVisual, Sprung),
    title: Option<Title>,
    time: SpriteVisual,
}

/// The sizes of things, by the font size.
const PILL: f32 = 2.0;
const BEAD: f32 = 1.7;

impl Track {
    pub fn new(
        kit: &Kit,
        into: &ContainerVisual,
        look: TrackLook,
        table: Turntable,
        leaving: &mut Leaving,
    ) -> Result<Self> {
        let mover = &kit.mover;
        let compositor = &mover.compositor;
        let root = compositor.CreateContainerVisual()?;
        root.SetSize(Vector2 {
            X: 0.0,
            Y: kit.height,
        })?;
        into.Children()?.InsertAtTop(&root)?;
        arrive(&root.cast()?, mover)?;
        let bar_size = (
            kit.painter.px(0.25 * kit.rem / kit.painter.scale),
            kit.painter.px(1.25 * kit.rem / kit.painter.scale),
        );
        let shell = Shell::new(kit, &root, &look)?;
        let sprite = |x: f32| -> Result<_> {
            let visual = compositor.CreateSpriteVisual()?;
            root.Children()?.InsertAtTop(&visual)?;
            let x = Sprung::new(visual.cast()?, X, x, mover)?;
            Ok((visual, x))
        };
        let parts = look.parts();
        let ringed = matches!(look.style, Style::Pill | Style::Tucked);
        let ring = parts.controls[1].filter(|_| ringed).map(|play| {
            let size = (BEAD * kit.rem).round();
            let at = (
                (play.x + (play.width - size) / 2.0).round(),
                ((kit.height - size) / 2.0).round(),
            );
            let (groove, line) = (color(kit.theme.text, 0.17), color(kit.theme.accent, 1.0));
            let spot = compositor.CreateContainerVisual()?;
            place(&spot.cast()?, at.0, at.1, size, size)?;
            root.Children()?.InsertAtTop(&spot)?;
            let (drawn, mirror) = kit.mirror(&spot, size, size, true)?;
            if let Some(mirror) = &mirror {
                let covered = look.cover.is_some() && look.art != Cover::Off;
                mirror.covered(kit, covered)?;
            }
            let ring = Ring::new(mover, &drawn, (0.0, 0.0), size, 0.09 * size, groove, line)?;
            let x = Sprung::new(spot.cast()?, X, at.0, mover)?;
            Ok::<_, windows_core::Error>((ring, x))
        });
        let ring = ring.transpose()?;
        let control = |index: usize| -> Result<Control> {
            let size = match (look.style, index) {
                (Style::Pill | Style::Tucked, 1) => 0.85,
                (Style::Pill, _) => 1.0,
                _ => 1.1,
            };
            let size = kit.painter.px(size * kit.rem / kit.painter.scale);
            let span = place_of(&look.places, index).unwrap_or_default();
            let (visual, x) = sprite((span.x + (span.width - size) / 2.0).round())?;
            visual.SetOpacity(0.0)?;
            Ok(Control { visual, x, size })
        };
        let row = compositor.CreateContainerVisual()?;
        row.SetSize(Vector2 {
            X: 0.0,
            Y: kit.height,
        })?;
        root.Children()?.InsertAtTop(&row)?;
        // Its bars are in the ink of the texts, like the rest beside them.
        let wide = parts.equalizer.unwrap_or_default().width;
        let (drawn, mirror) = kit.mirror(&row, wide, kit.height, true)?;
        let equalizer = parts.equalizer.unwrap_or_default();
        let mut track = Self {
            controls: [control(0)?, control(1)?, control(2)?],
            icon: sprite(parts.icon.unwrap_or_default().x.round())?,
            time: sprite(0.0)?.0,
            bars: bars(
                kit,
                &drawn,
                Span {
                    x: 0.0,
                    ..equalizer
                },
                bar_size,
            )?,
            bar_size,
            mirror,
            row: (
                row.clone(),
                Sprung::new(row.cast()?, X, equalizer.x.round(), mover)?,
            ),
            shell,
            ring,
            root,
            disc: None,
            table,
            title: None,
            look: look.clone(),
        };
        track.time.SetOpacity(0.0)?;
        track.cover(kit, leaving)?;
        track.controls(kit)?;
        track.app(kit)?;
        track.name(kit, leaving)?;
        track.clock(kit, look.time.is_some())?;
        track.go(kit)?;
        track.progress(kit, false)?;
        track.dance(kit)?;
        track.turn(kit, true)?;
        Ok(track)
    }

    pub fn table(&self) -> Turntable {
        self.table
    }

    pub fn update(&mut self, kit: &Kit, look: TrackLook, leaving: &mut Leaving) -> Result<()> {
        if look == self.look {
            return Ok(());
        }
        let before = std::mem::replace(&mut self.look, look);
        let look = &self.look;
        let moved = before.places != look.places;
        let recovered = before.cover != look.cover || before.art != look.art;
        let (retitled, rehovered) = (before.title != look.title, before.hovered != look.hovered);
        let (replayed, redanced) = (before.playing != look.playing, before.dance != look.dance);
        let (retimed, swapped) = (
            before.time != look.time,
            before.time.is_some() != look.time.is_some(),
        );
        let (reached, touched) = (before.progress != look.progress, before.on != look.on);
        // How far a cover has turned is its own. Another player's starts straight, and so does anything that isn't to turn.
        let other = before.player != self.look.player;
        if other || (recovered && !self.look.spin) {
            self.table = Turntable::default();
        }
        if recovered || moved {
            self.cover(kit, leaving)?;
        }
        if let Some(shell) = self.shell.as_mut().filter(|_| recovered) {
            shell.paint(kit, &self.look)?;
        }
        if replayed || recovered || touched {
            self.controls(kit)?;
        }
        if before.icon != self.look.icon {
            self.app(kit)?;
        }
        if recovered || moved || retitled {
            self.name(kit, leaving)?;
        } else if rehovered || replayed || swapped {
            self.scroll(kit)?;
        }
        if retimed || (rehovered && self.look.time.is_some()) {
            self.clock(kit, swapped)?;
        }
        if rehovered || moved || touched {
            self.go(kit)?;
        }
        if reached || moved {
            self.progress(kit, !moved)?;
        }
        if replayed || redanced {
            self.dance(kit)?;
        }
        self.turn(kit, other || recovered || moved)
    }

    /// Moves everything to where it is now, and shows what's there.
    fn go(&mut self, kit: &Kit) -> Result<()> {
        let mover = &kit.mover;
        let parts = self.look.parts().clone();
        for (control, span) in self.controls.iter_mut().zip(parts.controls) {
            if let Some(span) = span {
                let x = span.x + (span.width - control.size) / 2.0;
                control.x.go(x.round(), mover)?;
            }
            let to = if span.is_some() { 1.0 } else { 0.0 };
            mover.ease(&control.visual.cast()?, OPACITY, to, FADE)?;
        }
        if let Some(((ring, x), play)) = self.ring.as_mut().zip(parts.controls[1]) {
            let size = ring.visual.Size()?.X;
            x.go((play.x + (play.width - size) / 2.0).round(), mover)?;
        }
        if let Some(span) = parts.equalizer {
            self.row.1.go(span.x.round(), mover)?;
        }
        if let Some(span) = parts.icon {
            let inset = (span.width - self.icon.0.Size()?.X) / 2.0;
            self.icon.1.go((span.x + inset).round(), mover)?;
        }
        if let Some((shell, span)) = self.shell.as_mut().zip(self.look.places.shell) {
            shell.ground.go(span.x, span.width, mover)?;
            let on = self.look.on.and_then(|index| parts.controls[index]);
            if let Some((bead, shown)) = &mut shell.bead {
                if let Some(span) = on {
                    // It only glides from one to another, and comes in at the first one.
                    let size = (BEAD * kit.rem).round();
                    bead.slide((span.x + (span.width - size) / 2.0).round(), !*shown, mover)?;
                }
                if *shown != on.is_some() {
                    *shown = on.is_some();
                    let to = if *shown { 1.0 } else { 0.0 };
                    mover.ease(&bead.visual.cast()?, OPACITY, to, FADE)?;
                }
            }
        }
        Ok(())
    }

    /// Shows how far it is. A step of playing on is too small to be moved to.
    fn progress(&mut self, kit: &Kit, seen: bool) -> Result<()> {
        let part = self.look.progress;
        if let Some((ring, _)) = &mut self.ring {
            let far = (part - ring.part()).abs() > 0.04;
            ring.fill(part, seen && far, &kit.mover)?;
        }
        if let Some(fill) = self.shell.as_mut().and_then(|shell| shell.fill.as_mut()) {
            let width = self.look.places.shell.unwrap_or_default().width;
            let x = (part - 1.0) * width;
            let far = (x - fill.x()).abs() > 6.0;
            fill.slide(x, !(seen && far), &kit.mover)?;
            fill.stretch(width, &kit.mover)?;
        }
        Ok(())
    }

    fn app(&mut self, kit: &Kit) -> Result<()> {
        let there = self.look.parts().icon.zip(self.look.icon.clone());
        let Some((span, icon)) = there else {
            return self.icon.0.SetBrush(None);
        };
        let painter = &kit.painter;
        let (brush, size) = match icon {
            Some(picture) => {
                let surface = painter.picture(picture.width, picture.height, &picture.pixels)?;
                let brush = painter.brush(&surface)?;
                brush.SetStretch(CompositionStretch::Fill)?;
                let own = picture.width as f32;
                let near = (own - span.width).abs() < 1.5;
                let size = if near { own } else { span.width.round() };
                (brush.cast()?, size)
            }
            None => {
                let size = kit.rem.round();
                let surface = painter.surface(size, size, |canvas| {
                    canvas.icon(self.look.sign, 0.0, 0.0, size, kit.theme.text)
                })?;
                (self.over(kit, painter.brush(&surface)?.cast()?)?, size)
            }
        };
        let (visual, x) = &mut self.icon;
        visual.SetBrush(&brush)?;
        visual.SetSize(Vector2 { X: size, Y: size })?;
        let y = ((kit.height - size) / 2.0).round();
        kit.mover.ease(&visual.cast()?, h!("Offset.Y"), y, 0.001)?;
        x.jump((span.x + (span.width - size) / 2.0).round(), &kit.mover)
    }

    /// Writes how far it is, in the place of the title, which goes down as this comes from above.
    fn clock(&mut self, kit: &Kit, swapped: bool) -> Result<()> {
        let mover = &kit.mover;
        if let Some(text) = &self.look.time {
            let text = kit.painter.text(text, kit.rem / kit.painter.scale, false)?;
            let shape = kit.painter.text_brush(&text, kit.theme.text)?;
            self.time.SetBrush(&self.over(kit, shape)?)?;
            self.time.SetSize(Vector2 {
                X: text.width,
                Y: text.height,
            })?;
            let room = self.room();
            let x = (room.x + (room.width - text.width) / 2.0).round();
            mover.ease(&self.time.cast()?, X, x, 0.001)?;
        }
        if !swapped {
            return Ok(());
        }
        let on = self.look.time.is_some();
        let far = 0.45 * kit.height;
        let middle = ((kit.height - self.time.Size()?.Y) / 2.0).round();
        let ends = |on: bool| if on { (1.0, 0.0) } else { (0.0, far) };
        let (seen, away) = ends(on);
        let time = self.time.cast()?;
        mover.ease(&time, OPACITY, seen, FADE)?;
        mover.ease(&time, h!("Offset.Y"), middle - away, FADE)?;
        if let Some(title) = &self.title {
            let (seen, away) = ends(!on);
            let window = title.window.cast()?;
            mover.ease(&window, OPACITY, seen, FADE)?;
            mover.ease(&window, h!("Offset.Y"), away, FADE)?;
        }
        Ok(())
    }

    /// The cover: turned, drained of its colour as it fades, and faded, all in one effect.
    fn cover(&mut self, kit: &Kit, leaving: &mut Leaving) -> Result<()> {
        if let Some(mirror) = &self.mirror {
            let covered = self.look.cover.is_some() && self.look.art != Cover::Off;
            mirror.covered(kit, covered)?;
        }
        if let Some(disc) = self.disc.take() {
            leaving.add(&self.root, disc.visual.cast()?, &kit.mover)?;
        }
        let Some(cover) = self
            .look
            .cover
            .as_ref()
            .filter(|_| self.look.art != Cover::Off)
        else {
            return Ok(());
        };
        let (compositor, painter) = (&kit.mover.compositor, &kit.painter);
        let span = self.look.places.cover;
        let picture = compositor.CreateSurfaceBrushWithSurface(&painter.picture(
            cover.width,
            cover.height,
            &cover.pixels,
        )?)?;
        picture.SetStretch(CompositionStretch::None)?;
        picture.SetCenterPoint(Vector2 {
            X: span.width / 2.0,
            Y: kit.height / 2.0,
        })?;
        // A square as wide as the section and a little more, for its corners to stay covered while it turns.
        let fit = (span.width.hypot(kit.height) / cover.width as f32).max(0.01);
        picture.SetScale(Vector2 { X: fit, Y: fit })?;

        let end = (kit.height / 2.0 + 2.0) / span.width;
        let stops = match self.look.places.joined {
            Some(_) => {
                let soft = (1.2 * kit.height / span.width).min(0.35);
                joined_stops(self.look.art, end, self.look.places.ends, soft)
            }
            None => cover_stops(self.look.art, end),
        };
        let mask = painter.surface(span.width, 1.0, |canvas| {
            canvas.gradient(span.width, 1.0, false, Rgb(0xffffff), &stops)
        })?;
        let mask = compositor.CreateSurfaceBrushWithSurface(&mask)?;
        mask.SetStretch(CompositionStretch::Fill)?;

        let cover = || effects::input("cover");
        let fade = || effects::input("fade");
        let drained = effects::over(
            effects::saturate(cover()?, 0.0)?,
            effects::mask(cover()?, fade()?)?,
        )?;
        let effect = effects::mask(drained, fade()?)?;
        let brush = effects::brush(
            compositor,
            &effect,
            &[("cover", &picture.cast()?), ("fade", &mask.cast()?)],
        )?;
        let visual = compositor.CreateSpriteVisual()?;
        visual.SetBrush(&brush)?;
        place(&visual.cast()?, span.x, 0.0, span.width, kit.height)?;
        // Joined it's eased out beside something else, and round corners would show where it ends.
        let joined = self.look.places.joined.is_some();
        let [left, right] = self.look.places.ends.map(|end| {
            let radius = if end || joined { 0.0 } else { self.look.radius };
            Vector2 {
                X: radius,
                Y: radius,
            }
        });
        visual.SetClip(&compositor.CreateRectangleClipWithSidesAndRadius(
            0.0, 0.0, span.width, kit.height, left, right, right, left,
        )?)?;
        self.root.Children()?.InsertAtBottom(&visual)?;
        arrive(&visual.cast()?, &kit.mover)?;
        self.disc = Some(Disc { visual, picture });
        Ok(())
    }

    fn turn(&mut self, kit: &Kit, again: bool) -> Result<()> {
        let (on, now) = (
            self.look.spin && self.look.playing && kit.mover.animate,
            kit.mover.now(),
        );
        // Paused it stays as it is, and one that isn't to turn is straight.
        let changed = if self.look.spin {
            self.table.turn(on, now)
        } else {
            self.table.home(now)
        };
        let Some(disc) = &self.disc else {
            return Ok(());
        };
        if changed || again {
            if again && !changed {
                self.table.restart(on, now);
            }
            moves::spin(
                &disc.picture.cast()?,
                h!("RotationAngle"),
                &self.table,
                &kit.mover,
            )?;
        }
        Ok(())
    }

    /// Winds it up for another hour.
    pub fn wind(&mut self, kit: &Kit) -> Result<()> {
        self.turn(kit, true)
    }

    fn over(&self, kit: &Kit, shape: CompositionBrush) -> Result<CompositionBrush> {
        kit.adapted(&shape, self.disc.is_some())
    }

    fn controls(&mut self, kit: &Kit) -> Result<()> {
        let theme = kit.theme;
        let toggle = if self.look.playing {
            Icon::Pause
        } else {
            Icon::Play
        };
        let icons = [Icon::Previous, toggle, Icon::Next];
        for (index, icon) in icons.into_iter().enumerate() {
            let on = self.look.on == Some(index);
            let rgb = match self.look.style {
                Style::Pill => theme.accent,
                _ if on => theme.accent,
                _ => theme.text,
            };
            let size = self.controls[index].size;
            let surface = kit
                .painter
                .surface(size, size, |canvas| canvas.icon(icon, 0.0, 0.0, size, rgb))?;
            let shape: CompositionBrush = kit.painter.brush(&surface)?.cast()?;
            // The pill is a ground of its own.
            let brush = if self.look.style == Style::Pill || on {
                shape
            } else {
                self.over(kit, shape)?
            };
            let visual = &self.controls[index].visual;
            visual.SetBrush(&brush)?;
            let y = ((kit.height - size) / 2.0).round();
            visual.SetSize(Vector2 { X: size, Y: size })?;
            kit.mover.ease(&visual.cast()?, h!("Offset.Y"), y, 0.001)?;
        }
        Ok(())
    }

    fn name(&mut self, kit: &Kit, leaving: &mut Leaving) -> Result<()> {
        if let Some(old) = self.title.take() {
            leaving.add(&self.root, old.window.cast()?, &kit.mover)?;
        }
        let compositor = &kit.mover.compositor;
        let text: Text = kit
            .painter
            .text(&self.look.title, kit.rem / kit.painter.scale, false)?;
        let span = self.look.places.rest.title;
        let brush =
            kit.painter
                .brush(&kit.painter.surface(text.width, text.height, |canvas| {
                    canvas.text(&text, 0.0, 0.0, kit.theme.text)
                })?)?;
        let visual = compositor.CreateSpriteVisual()?;
        let shape: CompositionBrush = brush.cast()?;
        visual.SetBrush(&self.over(kit, shape)?)?;
        place(
            &visual.cast()?,
            0.0,
            ((kit.height - text.height) / 2.0).round(),
            span.width,
            text.height,
        )?;
        // Stays where the title may be, while the title itself moves aside for the controls.
        let window = compositor.CreateContainerVisual()?;
        place(&window.cast()?, 0.0, 0.0, span.width, kit.height)?;
        window.SetClip(&compositor.CreateInsetClip()?)?;
        window.Children()?.InsertAtTop(&visual)?;
        self.root.Children()?.InsertAtTop(&window)?;
        window.SetOpacity(0.0)?;
        if self.look.time.is_none() {
            arrive(&window.cast()?, &kit.mover)?;
        }
        let x = Sprung::new(window.cast()?, X, self.room().x.round(), &kit.mover)?;
        self.title = Some(Title {
            window,
            x,
            brush,
            width: text.width,
        });
        self.scroll(kit)
    }

    fn room(&self) -> Span {
        self.look.parts().title
    }

    /// Moves the title to where there's room for it, and scrolls it when that isn't enough.
    fn scroll(&mut self, kit: &Kit) -> Result<()> {
        let room = self.room();
        let moving = self.look.playing && self.look.time.is_none();
        let Some(title) = &mut self.title else {
            return Ok(());
        };
        title.x.go(room.x.round(), &kit.mover)?;
        kit.mover
            .ease(&title.window.cast()?, h!("Size.X"), room.width, FADE)?;
        let overflow = title.width - room.width;
        let brush = title.brush.cast()?;
        if overflow > 0.0 && moving && kit.mover.animate {
            moves::scroll(&brush, X, overflow.ceil(), &kit.mover)
        } else {
            kit.mover.ease(&brush, X, 0.0, FADE)
        }
    }

    /// Heights from 0 to 1, on the way there until the next ones come.
    pub fn heights(&self, heights: [f32; BARS]) -> Result<()> {
        for (bar, height) in self.bars.iter().zip(heights) {
            let (width, tall) = self.bar_size;
            bar.SetSize(Vector2 {
                X: width,
                Y: tall * (LOWEST + height * (1.0 - LOWEST)),
            })?;
        }
        Ok(())
    }

    fn dance(&self, kit: &Kit) -> Result<()> {
        let on = self.look.dance && self.look.playing && kit.mover.animate;
        let tall = self.bar_size.1;
        for (index, bar) in self.bars.iter().enumerate() {
            if !on {
                kit.mover
                    .ease(&bar.cast()?, h!("Size.Y"), tall * LOWEST, FADE)?;
                continue;
            }
            let animation = kit.mover.compositor.CreateScalarKeyFrameAnimation()?;
            animation.InsertKeyFrame(0.0, tall * LOWEST)?;
            animation.InsertKeyFrame(1.0, tall)?;
            animation.SetDuration(moves::time(0.62 + index as f64 * 0.11))?;
            animation.SetDirection(AnimationDirection::Alternate)?;
            animation.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
            bar.StartAnimation(h!("Size.Y"), &animation)?;
        }
        Ok(())
    }
}

fn place_of(places: &TrackPlaces, index: usize) -> Option<Span> {
    places.rest.controls[index].or(places.hovered.controls[index])
}

impl Shell {
    /// Of the ground and of what fills it.
    fn colors(kit: &Kit, look: &TrackLook) -> [Color; 2] {
        let theme = kit.theme;
        // Over a cover the capsule lets that through.
        let covered = look.cover.is_some() && look.art != Cover::Off;
        let (ground, full) = if covered && look.style == Style::Capsule {
            (0.45, 0.6)
        } else {
            (1.0, 1.0)
        };
        [
            color(theme.surface(), ground),
            color(theme.bg.mix(theme.accent, 0.3), full),
        ]
    }

    fn paint(&mut self, kit: &Kit, look: &TrackLook) -> Result<()> {
        let [ground, full] = Self::colors(kit, look);
        self.ground.paint(ground, &kit.mover)?;
        let fill = self.fill.as_mut();
        fill.map_or(Ok(()), |fill| fill.paint(full, &kit.mover))
    }

    fn new(kit: &Kit, into: &ContainerVisual, look: &TrackLook) -> Result<Option<Self>> {
        let Some(span) = look.places.shell else {
            return Ok(None);
        };
        let (mover, theme) = (&kit.mover, kit.theme);
        let height = (PILL * kit.rem).round();
        let y = ((kit.height - height) / 2.0).round();
        let [ground, full] = Self::colors(kit, look);
        let ground = Round::new(
            mover,
            into,
            (span.x, y),
            (span.width, height),
            height / 2.0,
            ground,
        )?;
        let fill = (look.style == Style::Capsule).then(|| {
            Round::new(
                mover,
                &ground.visual.cast()?,
                (-span.width, 0.0),
                (span.width, height),
                height / 2.0,
                full,
            )
        });
        let bead = (look.style == Style::Pill).then(|| {
            let size = (BEAD * kit.rem).round();
            let bead = Round::new(
                mover,
                into,
                (span.x, ((kit.height - size) / 2.0).round()),
                (size, size),
                size / 2.0,
                color(theme.bg.mix(theme.accent, 0.28), 1.0),
            )?;
            bead.visual.SetOpacity(0.0)?;
            Ok::<_, windows_core::Error>((bead, false))
        });
        Ok(Some(Self {
            ground,
            fill: fill.transpose()?,
            bead: bead.transpose()?,
        }))
    }
}

/// How much of its height a bar at rest has.
const LOWEST: f32 = 0.24;

fn bars(
    kit: &Kit,
    into: &ContainerVisual,
    span: Span,
    (width, height): (f32, f32),
) -> Result<Vec<SpriteVisual>> {
    if span.width == 0.0 {
        return Ok(Vec::new());
    }
    let compositor = &kit.mover.compositor;
    // Runs on the compositor whenever a size is set.
    let follow = compositor.CreateVector2KeyFrameAnimation()?;
    let linear = compositor.CreateLinearEasingFunction()?;
    follow.InsertExpressionKeyFrameWithEasingFunction(1.0, h!("this.FinalValue"), &linear)?;
    follow.SetDuration(moves::time(0.07))?;
    follow.SetTarget(h!("Size"))?;
    let implicit = compositor.CreateImplicitAnimationCollection()?;
    implicit.Insert(h!("Size"), &follow)?;

    let step = (width + 0.19 * kit.rem).round();
    let start = (span.x + (span.width - step * (BARS - 1) as f32 - width) / 2.0).round();
    (0..BARS)
        .map(|index| {
            let bar = compositor.CreateSpriteVisual()?;
            let rgb = kit
                .theme
                .volume_end
                .mix(kit.theme.volume_start, index as f32 * 0.25);
            bar.SetBrush(&kit.painter.bar(compositor, width, rgb)?)?;
            place(
                &bar.cast()?,
                start + index as f32 * step,
                (kit.height / 2.0).round(),
                width,
                height * LOWEST,
            )?;
            bar.SetAnchorPoint(Vector2 { X: 0.0, Y: 0.5 })?;
            bar.SetImplicitAnimations(&implicit)?;
            into.Children()?.InsertAtTop(&bar)?;
            Ok(bar)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::tests::with_kits;
    use quartz_core::{
        layout::{Content, TrackSize, places},
        settings::{Item, Settings},
    };

    #[test]
    fn a_track_changes_between_all_its_looks() {
        with_kits(2, |kit, root, leaving| {
            for style in Style::ALL {
                // Any widget can have one.
                let item = Item::named("cpu").unwrap();
                let size = TrackSize {
                    title: 120.0,
                    progress: 90.0,
                    style: *style,
                    bars: true,
                    icon: true,
                };
                let content = Content {
                    tracks: vec![(item, size)],
                    widgets: vec![(item, None)],
                    main: true,
                    ..Content::default()
                };
                let places = places(&Settings::default(), 1920.0, &content)
                    .track(item)
                    .unwrap()
                    .clone();
                let picture = Arc::new(Picture {
                    width: 8,
                    height: 8,
                    original: (8, 8),
                    pixels: vec![128; 8 * 8 * 4],
                });
                let look = TrackLook {
                    player: "a".into(),
                    title: "A song".into(),
                    time: None,
                    progress: 0.1,
                    cover: None,
                    style: *style,
                    art: Cover::Off,
                    icon: None,
                    sign: Icon::Music,
                    playing: false,
                    spin: false,
                    hovered: false,
                    on: None,
                    dance: true,
                    places,
                    radius: 10.0,
                };
                let table = Turntable::default();
                let seen = |track: &Track| {
                    let title = track.title.as_ref().unwrap();
                    (title.width > 0.0, track.look.time.is_some())
                };
                let mut track = Track::new(kit, root, look.clone(), table, leaving).unwrap();
                assert_eq!(seen(&track), (true, false));
                for (at, art) in Cover::ALL.iter().enumerate() {
                    let time = (at % 2 == 1).then(|| format!("0:0{at}/3:20"));
                    let next = TrackLook {
                        cover: Some(picture.clone()),
                        art: *art,
                        time: time.clone(),
                        progress: 0.3 * at as f32,
                        icon: [None, Some(None), Some(Some(picture.clone()))][at % 3].clone(),
                        playing: at % 2 == 0,
                        spin: true,
                        hovered: at > 0,
                        on: at.checked_sub(1).filter(|index| *index < 3),
                        title: format!("Song {at}"),
                        ..look.clone()
                    };
                    track.update(kit, next.clone(), leaving).unwrap();
                    assert_eq!(track.disc.is_some(), *art != Cover::Off);
                    // The same from nothing, as after a change of the settings.
                    let new = Track::new(kit, root, next, table, leaving).unwrap();
                    assert_eq!(seen(&new), (true, time.is_some()));
                    assert_eq!(new.time.Size().unwrap().X > 0.0, time.is_some());
                }
                // A turned cover isn't handed on to another player, or to what stays straight.
                for (player, spin) in [("b", true), ("c", false)] {
                    let mut turning = TrackLook {
                        playing: true,
                        spin: true,
                        ..look.clone()
                    };
                    track.update(kit, turning.clone(), leaving).unwrap();
                    assert!(track.table.turning());
                    (turning.player, turning.spin) = (player.into(), spin);
                    turning.playing = false;
                    track.update(kit, turning, leaving).unwrap();
                    let turned = (track.table.turning(), track.table.start_angle());
                    assert_eq!(turned, (false, 0.0), "{player}");
                }
                let round = matches!(style, Style::Pill | Style::Tucked);
                assert_eq!(track.ring.is_some(), round);
                let shell = track.shell.as_ref();
                let fill = shell.is_some_and(|shell| shell.fill.is_some());
                assert_eq!(fill, *style == Style::Capsule);
            }
        });
    }
}
