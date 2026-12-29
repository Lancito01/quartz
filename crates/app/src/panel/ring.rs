//! The line around the tile that's in use, in a list of them.

use super::*;

/// How far it is from its tile.
const OUT: f32 = 3.0;

pub(super) struct Ring {
    visual: SpriteVisual,
    x: Sprung,
    y: Sprung,
    seen: bool,
}

impl Ring {
    pub fn new(
        build: &Builder,
        body: &ContainerVisual,
        current: Option<usize>,
        place: &RowPlace,
    ) -> Result<Self> {
        let tile = place.options[current.unwrap_or(0)];
        let visual = build.outline(body, tile, OUT, 12.0, build.tone)?;
        visual.SetIsVisible(current.is_some())?;
        let along = |property, to: f32| {
            Sprung::new(visual.cast()?, property, build.px(to - OUT), build.mover)
        };
        Ok(Self {
            x: along(X, tile.x)?,
            y: along(h!("Offset.Y"), tile.y)?,
            visual,
            seen: current.is_some(),
        })
    }

    /// To the tile that's in use now, if there's one.
    pub fn go(&mut self, build: &Builder, current: Option<usize>, place: &RowPlace) -> Result<()> {
        if let Some(tile) = current.map(|now| place.options[now]) {
            self.x.go(build.px(tile.x - OUT), build.mover)?;
            self.y.go(build.px(tile.y - OUT), build.mover)?;
        }
        self.seen = current.is_some();
        self.visual.SetIsVisible(self.seen)
    }

    /// The tile it's drawn around.
    pub fn around(&self, build: &Builder, place: &RowPlace) -> Option<usize> {
        let at = |tile: &Rect| {
            let [x, y] = [tile.x, tile.y].map(|to| build.px(to - OUT));
            (x, y) == (self.x.target(), self.y.target())
        };
        place.options.iter().position(at).filter(|_| self.seen)
    }
}
