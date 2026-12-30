//! What a widget has beside its words for as long as it's so, like that someone listens: a sign for each, on a ground that's
//! seen over anything.

use crate::view::{Kit, Leaving, arrive, place, symbol};
use quartz_core::{
    flyout::over,
    layout::{SIGN, SIGN_GAP, SIGN_PAD, Span},
    widget::Symbol,
};
use quartz_gfx::{
    color,
    moves::{Sprung, X},
    shapes::Round,
};
use windows::UI::Composition::ContainerVisual;
use windows_core::{Interface, Result};

/// How high it is, by the font size.
const TALL: f32 = 1.75;

pub struct Signs {
    into: ContainerVisual,
    shown: Option<(Vec<Symbol>, ContainerVisual, Sprung)>,
}

impl Signs {
    pub fn new(into: &ContainerVisual) -> Self {
        Self {
            into: into.clone(),
            shown: None,
        }
    }

    pub fn drawn(&self) -> &[Symbol] {
        self.shown.as_ref().map_or(&[], |shown| &shown.0)
    }

    pub fn update(
        &mut self,
        kit: &Kit,
        signs: &[Symbol],
        span: Option<Span>,
        leaving: &mut Leaving,
    ) -> Result<()> {
        let span = span.filter(|_| !signs.is_empty());
        let same = |shown: &(Vec<Symbol>, _, _)| span.is_some() && shown.0 == signs;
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
        for (at, sign) in signs.iter().enumerate() {
            let icon = symbol(*sign);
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
        self.shown = Some((signs.into(), root, x));
        Ok(())
    }
}
