//! Dials with a number under them.

use crate::view::{FADE, Kit, Leaving, arrive, place};
use quartz_core::{
    color::Rgb,
    flyout::{Ink, grounds},
    layout::ring_x,
    presets::Theme,
    widget::{Drawn, Ringed},
};
use quartz_gfx::{
    color,
    moves::{OPACITY, X},
    paint::Icon,
    shapes::Ring,
};
use windows::UI::Composition::{CompositionBrush, ContainerVisual, SpriteVisual, Visual};
use windows_core::{Interface, Result, h};
use windows_numerics::{Vector2, Vector3};

/// A reading that moves less than this jumps there, as nobody would see the difference and easing costs frames.
const EASE_FROM: u8 = 3;

#[derive(Clone, Debug, PartialEq)]
pub struct DialLook {
    pub icon: Icon,
    pub color: Rgb,
    /// How much of the ring there is, and the number that's said of it.
    pub percent: u8,
    pub number: u8,
    /// Whether its number shows.
    pub hovered: bool,
    pub pressed: bool,
    /// A bare picture has none, and a button only while something is coming.
    pub ring: bool,
    /// Its colour says that something is up, which it keeps where the rest is in the ink of the texts.
    pub alert: bool,
}

impl DialLook {
    /// One ring of several, which is quiet until it stands out.
    pub fn ringed(theme: &Theme, one: &Ringed, hovered: bool) -> Self {
        Self {
            icon: crate::view::symbol(one.symbol),
            color: if one.alert {
                theme.cpu_high_usage
            } else {
                theme.text.mix(theme.bg, 0.2)
            },
            percent: one.percent,
            number: one.number,
            hovered,
            pressed: false,
            ring: true,
            alert: one.alert,
        }
    }

    /// A widget's ring in a colour of the theme by its name.
    pub fn gauge(
        theme: &Theme,
        icon: Icon,
        color: &str,
        (percent, alert): (u8, bool),
        hovered: bool,
    ) -> Self {
        Self {
            icon,
            color: quartz_core::colors::of(theme, color).unwrap_or(theme.memory),
            percent,
            number: percent,
            hovered,
            pressed: false,
            ring: true,
            alert,
        }
    }

    /// A widget's ring, with its color, how full it is and its number.
    pub fn widget(
        theme: &Theme,
        icon: Drawn,
        (color, percent, number): (Option<Rgb>, u8, u8),
        (hovered, pressed): (bool, bool),
    ) -> Self {
        Self {
            icon: Icon::Drawn(icon),
            color: color.unwrap_or(theme.memory),
            percent,
            number,
            hovered,
            pressed,
            ring: true,
            alert: false,
        }
    }

    /// A widget's picture without a ring.
    pub fn bare(
        theme: &Theme,
        icon: Icon,
        (number, ink, alert): (u8, Ink, bool),
        (hovered, pressed): (bool, bool),
    ) -> Self {
        Self {
            icon,
            color: match ink {
                Ink::Text => theme.text,
                other => other.on(theme, &grounds(theme, None)),
            },
            percent: number,
            number,
            hovered: hovered && !alert,
            pressed,
            ring: false,
            alert,
        }
    }

    pub fn gear(theme: &Theme, pressed: bool) -> Self {
        Self {
            ..Self::button(theme, Icon::Gear, None, pressed)
        }
    }

    /// A button, with a ring that gets empty until what's `coming` is there.
    pub fn button(theme: &Theme, icon: Icon, coming: Option<u8>, pressed: bool) -> Self {
        Self {
            icon,
            color: if coming.is_some() {
                theme.accent
            } else {
                theme.memory
            },
            percent: coming.unwrap_or_default(),
            number: 0,
            hovered: false,
            pressed,
            ring: coming.is_some(),
            alert: coming.is_some(),
        }
    }
}

/// Several side by side.
pub struct Dials {
    root: ContainerVisual,
    all: Vec<(ContainerVisual, Dial)>,
}

impl Dials {
    pub fn new(into: &ContainerVisual) -> Result<Self> {
        let root = into.Compositor()?.CreateContainerVisual()?;
        into.Children()?.InsertAtTop(&root)?;
        Ok(Self {
            root,
            all: Vec::new(),
        })
    }

    pub fn update(&mut self, kit: &Kit, looks: Vec<DialLook>, leaving: &mut Leaving) -> Result<()> {
        while self.all.len() > looks.len()
            && let Some((gone, _)) = self.all.pop()
        {
            self.root.Children()?.Remove(&gone)?;
        }
        for (at, look) in looks.into_iter().enumerate() {
            if let Some((_, dial)) = self.all.get_mut(at) {
                dial.update(kit, look, leaving)?;
                continue;
            }
            let place = kit.mover.compositor.CreateContainerVisual()?;
            place.SetOffset(Vector3 {
                X: ring_x(kit.rem, at).round(),
                Y: 0.0,
                Z: 0.0,
            })?;
            place.SetOpacity(0.0)?;
            kit.mover.ease(&place.cast()?, OPACITY, 1.0, FADE)?;
            self.root.Children()?.InsertAtTop(&place)?;
            let dial = Dial::new(kit, &place, look)?;
            self.all.push((place, dial));
        }
        Ok(())
    }
}

pub struct Dial {
    look: DialLook,
    size: f32,
    /// All of it, which gives way under a press.
    middle: ContainerVisual,
    face: ContainerVisual,
    /// The ring and the icon, in one colour. Another colour is another of these, faded in over it.
    layer: ContainerVisual,
    ring: Option<Ring>,
    /// What the ring is seen in, which is another visual than its own where it's in the ink of the texts.
    ringed: Option<Visual>,
    icon: SpriteVisual,
    number: SpriteVisual,
}

impl Dial {
    pub fn new(kit: &Kit, into: &ContainerVisual, look: DialLook) -> Result<Self> {
        let compositor = &kit.mover.compositor;
        let size = (2.0 * kit.rem).round();
        let top = ((kit.height - size) / 2.0).round();
        let middle = compositor.CreateContainerVisual()?;
        place(&middle.cast()?, 0.0, top, size, size)?;
        middle.SetCenterPoint(Vector3 {
            X: size / 2.0,
            Y: size / 2.0,
            Z: 0.0,
        })?;
        into.Children()?.InsertAtTop(&middle)?;
        let face = compositor.CreateContainerVisual()?;
        face.SetSize(Vector2 { X: size, Y: size })?;
        middle.Children()?.InsertAtTop(&face)?;
        let (layer, icon) = Self::layer(kit, &face, size)?;
        let number = compositor.CreateSpriteVisual()?;
        middle.Children()?.InsertAtTop(&number)?;
        let mut dial = Self {
            look,
            size,
            middle,
            face,
            layer,
            ring: None,
            ringed: None,
            icon,
            number,
        };
        dial.set_ring(kit, 0)?;
        dial.draw_icon(kit)?;
        dial.draw_number(kit)?;
        dial.swap(kit, false)?;
        Ok(dial)
    }

    fn layer(
        kit: &Kit,
        face: &ContainerVisual,
        size: f32,
    ) -> Result<(ContainerVisual, SpriteVisual)> {
        let layer = kit.mover.compositor.CreateContainerVisual()?;
        layer.SetSize(Vector2 { X: size, Y: size })?;
        face.Children()?.InsertAtTop(&layer)?;
        let icon = kit.mover.compositor.CreateSpriteVisual()?;
        layer.Children()?.InsertAtTop(&icon)?;
        Ok((layer, icon))
    }

    /// Puts the ring there, filled from `from` percent on, or takes it away.
    fn set_ring(&mut self, kit: &Kit, from: u8) -> Result<()> {
        self.ring = None;
        if let Some(seen) = self.ringed.take() {
            self.layer.Children()?.Remove(&seen)?;
        }
        if self.look.ring {
            let (into, mirror) = if self.look.alert {
                (self.layer.clone(), None)
            } else {
                kit.mirror(&self.layer, self.size, self.size, false)?
            };
            let mut ring = Ring::new(
                &kit.mover,
                &into,
                (0.0, 0.0),
                self.size,
                0.09 * self.size,
                color(kit.theme.text, 0.17),
                color(self.look.color, 1.0),
            )?;
            ring.start_at(f32::from(from) / 100.0)?;
            let slowly = from == 0 || kit.ambient && self.look.percent.abs_diff(from) >= EASE_FROM;
            ring.fill(f32::from(self.look.percent) / 100.0, slowly, &kit.mover)?;
            self.ringed = Some(match &mirror {
                Some(mirror) => mirror.visual().cast()?,
                None => ring.visual.cast()?,
            });
            self.ring = Some(ring);
        }
        Ok(())
    }

    /// Another layer in the new colour takes the place of the one there, with its ring as full as that was, and fades
    /// over it while things move by themselves.
    fn recolor(&mut self, kit: &Kit, before: &DialLook, leaving: &mut Leaving) -> Result<()> {
        let percent = f32::from(self.look.percent) / 100.0;
        // The old one goes on to the new reading, under the new one.
        if let Some(ring) = &mut self.ring {
            ring.fill(percent, kit.ambient, &kit.mover)?;
        }
        let (layer, icon) = Self::layer(kit, &self.face, self.size)?;
        let old = std::mem::replace(&mut self.layer, layer);
        self.icon = icon;
        (self.ring, self.ringed) = (None, None);
        self.set_ring(kit, before.percent)?;
        self.draw_icon(kit)?;
        self.take_over(kit, &self.face, old.cast()?, &self.layer.cast()?, leaving)?;
        // Nobody sees the number until it's hovered, and `swap` brings it then.
        if self.look.hovered && before.hovered {
            let number = kit.mover.compositor.CreateSpriteVisual()?;
            self.middle.Children()?.InsertAtTop(&number)?;
            let old = std::mem::replace(&mut self.number, number);
            self.draw_number(kit)?;
            self.number.SetOffset(old.Offset()?)?;
            self.swap(kit, false)?;
            self.take_over(
                kit,
                &self.middle,
                old.cast()?,
                &self.number.cast()?,
                leaving,
            )?;
        }
        Ok(())
    }

    fn take_over(
        &self,
        kit: &Kit,
        from: &ContainerVisual,
        old: Visual,
        new: &Visual,
        leaving: &mut Leaving,
    ) -> Result<()> {
        if kit.ambient {
            arrive(new, &kit.mover)?;
            leaving.add(from, old, &kit.mover)
        } else {
            from.Children()?.Remove(&old)
        }
    }

    pub fn update(&mut self, kit: &Kit, look: DialLook, leaving: &mut Leaving) -> Result<()> {
        if look == self.look {
            return Ok(());
        }
        let before = std::mem::replace(&mut self.look, look);
        let ringed = self.look.ring != before.ring;
        let recolored =
            !ringed && (self.look.color, self.look.alert) != (before.color, before.alert);
        if ringed {
            self.set_ring(kit, 0)?;
        } else if recolored {
            self.recolor(kit, &before, leaving)?;
        }
        let look = &self.look;
        if let Some(ring) = &mut self.ring
            && !recolored
        {
            ring.fill(
                f32::from(look.percent) / 100.0,
                kit.ambient && look.percent.abs_diff(before.percent) >= EASE_FROM,
                &kit.mover,
            )?;
        }
        let (redrawn, renumbered, swapped) = (
            ringed || !recolored && look.icon != before.icon,
            look.number != before.number,
            look.hovered != before.hovered,
        );
        if self.look.pressed != before.pressed {
            let size = if self.look.pressed { 0.84 } else { 1.0 };
            for side in [h!("Scale.X"), h!("Scale.Y")] {
                kit.mover.ease(&self.middle.cast()?, side, size, 0.12)?;
            }
        }
        if redrawn {
            self.draw_icon(kit)?;
        }
        // Nobody sees it until it's hovered.
        if (renumbered && self.look.hovered) || swapped {
            self.draw_number(kit)?;
        }
        if swapped {
            self.swap(kit, true)
        } else {
            Ok(())
        }
    }

    /// In the ink of the texts, unless its own colour says something.
    fn inked(&self, kit: &Kit, shape: CompositionBrush) -> Result<CompositionBrush> {
        if self.look.alert {
            Ok(shape)
        } else {
            kit.readable(&shape, false)
        }
    }

    fn draw_icon(&self, kit: &Kit) -> Result<()> {
        let size = (if self.ring.is_some() { 1.0 } else { 1.3 } * kit.rem).round();
        let at = ((self.size - size) / 2.0).round();
        let surface = kit.painter.surface(size, size, |canvas| {
            canvas.icon(self.look.icon, 0.0, 0.0, size, self.look.color)
        })?;
        self.icon
            .SetBrush(&self.inked(kit, kit.painter.brush(&surface)?.cast()?)?)?;
        place(&self.icon.cast()?, at, at, size, size)
    }

    fn draw_number(&self, kit: &Kit) -> Result<()> {
        let rem = kit.rem / kit.painter.scale;
        // Three digits are smaller, so that a full one still fits.
        let number = kit.painter.text(
            &self.look.number.to_string(),
            if self.look.number >= 100 { 0.85 } else { 1.0 } * rem,
            false,
        )?;
        let sign = kit.painter.text("%", 0.7 * rem, false)?;
        let (width, height) = (number.width + sign.width, number.height);
        let surface = kit.painter.surface(width, height, |canvas| {
            canvas.text(&number, 0.0, 0.0, self.look.color)?;
            // On the same line, as most of a text's height is above it.
            canvas.text(
                &sign,
                number.width,
                (height - sign.height) * 0.78,
                self.look.color,
            )
        })?;
        self.number
            .SetBrush(&self.inked(kit, kit.painter.brush(&surface)?.cast()?)?)?;
        self.number.SetSize(Vector2 {
            X: width,
            Y: height,
        })?;
        kit.mover.ease(
            &self.number.cast()?,
            X,
            ((self.size - width) / 2.0).round(),
            0.001,
        )
    }

    /// The face goes down as the number comes from above.
    fn swap(&self, kit: &Kit, slowly: bool) -> Result<()> {
        let (hovered, seconds) = (self.look.hovered, if slowly { FADE } else { 0.001 });
        let far = 0.6 * self.size;
        let middle = ((self.size - self.number.Size()?.Y) / 2.0).round();
        let ease = |object, property, to, seconds| kit.mover.ease(object, property, to, seconds);
        let (face, number) = (self.face.cast()?, self.number.cast()?);
        ease(&face, OPACITY, if hovered { 0.0 } else { 1.0 }, seconds)?;
        ease(
            &face,
            h!("Offset.Y"),
            if hovered { far } else { 0.0 },
            seconds,
        )?;
        ease(&number, OPACITY, if hovered { 1.0 } else { 0.0 }, seconds)?;
        ease(
            &number,
            h!("Offset.Y"),
            if hovered { middle } else { middle - far },
            seconds,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::tests::with_kits;
    use quartz_core::{presets::PRESETS, settings::Settings};

    /// A widget's picture without a ring, as for a volume.
    fn bare(theme: &Theme, ink: Ink, alert: bool, touched: (bool, bool)) -> DialLook {
        DialLook::bare(theme, Icon::Muted, (40, ink, alert), touched)
    }

    #[test]
    fn a_bare_picture_is_plain_unless_an_ink_is_named() {
        for theme in &quartz_core::presets::PRESETS {
            assert_eq!(
                bare(theme, Ink::Text, false, (false, false)).color,
                theme.text,
                "{}",
                theme.name
            );
            let marked = bare(theme, Ink::Start, true, (false, false)).color;
            assert!(
                marked.contrast(theme.bg) >= 4.5,
                "{}: {marked:?}",
                theme.name
            );
        }
        let tau = quartz_core::color::theme("tau").unwrap();
        assert_ne!(bare(tau, Ink::Start, true, (false, false)).color, tau.text);
    }

    #[test]
    fn what_is_up_shows_under_the_pointer() {
        let settings = Settings::default();
        let theme = settings.theme();
        let look = |alert, hovered| bare(&theme, Ink::Text, alert, (hovered, true));
        assert!(look(false, true).hovered && !look(false, false).hovered);
        // The number would hide it.
        assert!(!look(true, true).hovered);
        assert!(look(true, true).pressed && !look(true, true).ring);
        // A click does nothing on a widget's, so it doesn't look like it.
        assert!(!DialLook::gauge(&theme, Icon::Memory, "memory", (5, false), true).pressed);
    }

    #[test]
    fn another_colour_leaves_the_ring_as_full_as_it_was() {
        with_kits(PRESETS.len().min(2), |kit, root, leaving| {
            let at = |percent, alert| DialLook {
                percent,
                number: percent,
                alert,
                color: if alert {
                    kit.theme.memory_high_usage
                } else {
                    kit.theme.memory
                },
                ..DialLook::ringed(
                    &kit.theme,
                    &Ringed {
                        symbol: quartz_core::widget::Symbol::Gauge,
                        percent,
                        number: percent,
                        alert,
                    },
                    false,
                )
            };
            let mut dial = Dial::new(kit, root, at(79, false)).unwrap();
            for (percent, alert, from) in [(81, true, 0.79), (78, false, 0.81)] {
                dial.update(kit, at(percent, alert), leaving).unwrap();
                let ring = dial.ring.as_ref().unwrap();
                assert!((ring.set_at().unwrap() - from).abs() < 0.001);
                assert_eq!(ring.part(), f32::from(percent) / 100.0);
            }
            // The two old colours, fading.
            assert_eq!(leaving.len(), 2);
        });
    }
}
