//! Beside the clock while a program listens through the microphone or looks through a camera: a sign for each, on a ground
//! that's seen over anything.

use crate::view::{Kit, Leaving, arrive, place};
use quartz_core::{
    flyout::over,
    layout::{SIGN, SIGN_GAP, SIGN_PAD, Span},
};
use quartz_gfx::{
    color,
    moves::{Sprung, X},
    paint::Icon,
    shapes::Round,
};
use windows::UI::Composition::ContainerVisual;
use windows_core::{Interface, Result};

/// How high it is, by the font size.
const TALL: f32 = 1.75;

pub struct Signs {
    into: ContainerVisual,
    shown: Option<([bool; 2], ContainerVisual, Sprung)>,
}

impl Signs {
    pub fn new(into: &ContainerVisual) -> Self {
        Self {
            into: into.clone(),
            shown: None,
        }
    }

    /// Whether there's a sign for a microphone, and for a camera.
    pub fn drawn(&self) -> [bool; 2] {
        self.shown.as_ref().map_or([false; 2], |shown| shown.0)
    }

    pub fn update(
        &mut self,
        kit: &Kit,
        used: [bool; 2],
        span: Option<Span>,
        leaving: &mut Leaving,
    ) -> Result<()> {
        let span = span.filter(|_| used != [false; 2]);
        let same = |shown: &([bool; 2], _, _)| span.is_some() && shown.0 == used;
        if let Some((_, root, _)) = self.shown.take_if(|shown| !same(shown)) {
            leaving.add(&self.into, root.cast()?, &kit.mover)?;
        }
        let Some(span) = span else { return Ok(()) };
        if let Some((_, _, x)) = &mut self.shown {
            return x.go(span.x.round(), &kit.mover);
        }
        let root = kit.mover.compositor.CreateContainerVisual()?;
        root.SetSize(windows_numerics::Vector2 {
            X: span.width,
            Y: kit.height,
        })?;
        self.into.Children()?.InsertAtTop(&root)?;
        let (rem, theme) = (kit.rem, &kit.theme);
        let tall = (TALL * rem).round();
        let top = ((kit.height - tall) / 2.0).round();
        let fill = color(theme.accent, 1.0);
        Round::new(
            &kit.mover,
            &root,
            (0.0, top),
            (span.width, tall),
            tall / 2.0,
            fill,
        )?;
        let ink = over(theme, &[theme.accent], true);
        let side = (SIGN * rem).round();
        let icons = [Icon::Microphone, Icon::Camera];
        let icons = icons.into_iter().zip(used).filter(|(_, used)| *used);
        for (at, (icon, _)) in icons.enumerate() {
            let visual = kit.mover.compositor.CreateSpriteVisual()?;
            let surface = kit
                .painter
                .surface(side, side, |canvas| canvas.icon(icon, 0.0, 0.0, side, ink))?;
            visual.SetBrush(&kit.painter.brush(&surface)?)?;
            let x = (SIGN_PAD + at as f32 * (SIGN + SIGN_GAP)) * rem;
            let y = (kit.height - side) / 2.0;
            place(&visual.cast()?, x.round(), y.round(), side, side)?;
            root.Children()?.InsertAtTop(&visual)?;
        }
        arrive(&root.cast()?, &kit.mover)?;
        let x = Sprung::new(root.cast()?, X, span.x.round(), &kit.mover)?;
        self.shown = Some((used, root, x));
        Ok(())
    }
}
