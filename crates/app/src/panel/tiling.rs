//! The page about tiling: the picked place, whose settings show as if they were the usual ones, and pictures of the layouts.

use super::*;
use quartz_core::tiling::{
    Exception, Layout as Way, Options, Place,
    layouts::{Size, sample},
};

/// How tall a picture is, and what's left of its tile around it.
const PICTURE: f32 = 60.0;
const AROUND: f32 = 12.0;

impl Shown {
    /// With the settings of a place in place of the usual ones, if it's still there.
    pub(super) fn at(mut self, id: &str) -> Self {
        self.place = self
            .places
            .iter()
            .position(|place| place.id == id)
            .unwrap_or(0);
        self.settings.tiling = self.tiling.at(self.picked());
        self
    }

    fn picked(&self) -> &Place {
        const EVERYWHERE: &Place = &Place::Everywhere;
        self.places
            .get(self.place)
            .map_or(EVERYWHERE, |named| &named.place)
    }

    pub(super) fn place_id(&self) -> &str {
        self.places.get(self.place).map_or("", |named| &named.id)
    }

    /// Which of the places have settings of their own.
    pub(super) fn own(&self) -> Vec<bool> {
        let own = |named: &quartz_core::tiling::Named| self.tiling.is_own(&named.place);
        self.places.iter().map(own).collect()
    }

    /// The value of a row, which isn't always in the file.
    pub(super) fn value(&self, row: &form::Row) -> Value {
        match row.control {
            Control::Places => json!(self.place_id()),
            _ if row.path == form::STARTUP => json!(self.startup),
            Control::Own => json!(self.tiling.is_own(self.picked())),
            _ => row.seen_as(self.read(row.path), &self.settings),
        }
    }

    pub(super) fn layouts(&self) -> Vec<(String, String)> {
        let everywhere = *self.picked() == Place::Everywhere;
        let all = if everywhere { Way::real() } else { Way::ALL };
        all.iter()
            .map(|one| (text_of(&json!(one)), one.name().to_owned()))
            .collect()
    }

    fn size(&self) -> Size {
        let named = self.places.get(self.place);
        Size {
            width: named.map_or(1920.0, |named| named.width),
            height: named.map_or(1080.0, |named| named.height),
        }
    }

    /// What the pictures go by.
    pub(super) fn look(&self) -> (Options, Size) {
        (self.settings.tiling.options(), self.size())
    }
}

impl Panel {
    /// What was asked for, for the place that's picked. Picking one is done here.
    pub(super) fn placed(&mut self, ask: Ask) -> Result<Option<Ask>> {
        let ask = match self.look_asked(ask)? {
            Ok(done) => return Ok(done),
            Err(other) => other,
        };
        let (path, value) = match ask {
            Ask::Set(path, value) => (path, value),
            other => return Ok(Some(other)),
        };
        let shown = &self.shown;
        // Rows without a path are the place and its switch.
        if let ("", Value::String(id)) = (path, &value) {
            let mut next = shown.clone();
            next.settings.tiling = next.tiling.clone();
            self.follow_shown(next.at(id))?;
            return Ok(None);
        }
        let place = shown.picked();
        let change = match (path, &value) {
            ("", Value::Bool(false)) => {
                return Ok(shown
                    .tiling
                    .forgotten(place)
                    .map(|(path, all)| Ask::Set(path, all)));
            }
            ("", _) => Some(Exception {
                layout: Some(shown.settings.tiling.layout),
                ..Exception::default()
            }),
            _ => path
                .strip_prefix("tiling.")
                .filter(|_| *place != Place::Everywhere)
                .and_then(|path| Exception::only(path, value.clone())),
        };
        let changed = change.and_then(|change| shown.tiling.changed(place, &change));
        Ok(Some(
            changed.map_or(Ask::Set(path, value), |(path, all)| Ask::Set(path, all)),
        ))
    }
}

impl Builder<'_> {
    /// A picture of a layout in the upper part of its tile.
    pub(super) fn layout(
        &self,
        visual: &SpriteVisual,
        tile: Rect,
        layout: Way,
        (options, size): &(Options, Size),
    ) -> Result<()> {
        let most = tile.width - 2.0 * AROUND;
        let wide = (PICTURE * (size.width / size.height) as f32).min(most);
        let tall = (wide * (size.height / size.width) as f32).min(PICTURE);
        let (width, height) = (self.px(wide), self.px(tall));
        let radius = self.px(3.5);
        let surface = self.painter.surface(width, height, |canvas| {
            let Some(plan) = sample(layout, options, *size) else {
                return canvas.rim(
                    width,
                    height,
                    radius,
                    self.px(1.5),
                    self.theme.text,
                    0.4,
                    0.4,
                );
            };
            let areas: Vec<_> = plan
                .areas()
                .iter()
                .map(|a| [a.x, a.y, a.width, a.height].map(|n| n as f32))
                .collect();
            let (at, size, gap) = ((0.0, 0.0), (width, height), self.px(1.5));
            crate::tilemap::paint(canvas, &areas, at, size, gap, radius, self.tone)
        })?;
        visual.SetBrush(&self.painter.brush(&surface)?)?;
        visual.SetSize(Vector2 {
            X: width,
            Y: height,
        })?;
        visual.SetOffset(Vector3 {
            X: self.px(tile.x + (tile.width - wide) / 2.0).round(),
            Y: self.px(tile.y + AROUND + (PICTURE - tall) / 2.0).round(),
            Z: 0.0,
        })
    }

    /// The tiles of all layouts, with a ring around the one in use.
    pub(super) fn layouts(
        &self,
        body: &ContainerVisual,
        place: &RowPlace,
        shown: &Shown,
    ) -> Result<Widget> {
        let look = shown.look();
        let mut pictures = Vec::new();
        for ((tile, layout), (_, name)) in place.options.iter().zip(Way::ALL).zip(shown.layouts()) {
            self.round(body, *tile, 12.0, self.theme.text, 0.06)?;
            let picture = self.mover.compositor.CreateSpriteVisual()?;
            self.layout(&picture, *tile, *layout, &look)?;
            body.Children()?.InsertAtTop(&picture)?;
            pictures.push(picture);
            let at = (tile.x + tile.width / 2.0, tile.bottom() - 14.0);
            self.text(body, &name, (SMALL, true), self.theme.text, at, 0.5)?;
        }
        let current = chosen(&place.row.control, &shown.value(place.row), shown);
        Ok(Widget::Layouts {
            pictures,
            ring: Ring::new(self, body, current, place)?,
            look,
        })
    }

    /// The places, of which one is picked. Those with settings of their own have a dot.
    pub(super) fn places(
        &self,
        body: &ContainerVisual,
        place: &RowPlace,
        shown: &Shown,
    ) -> Result<Widget> {
        let theme = self.theme;
        for (index, (chip, own)) in place.options.iter().zip(shown.own()).enumerate() {
            let on = index == shown.place;
            let (back, alpha) = if on {
                (self.tone, 1.0)
            } else {
                (theme.text, 0.09)
            };
            self.round(body, *chip, 9.0, back, alpha)?;
            let rgb = if on { theme.bg } else { theme.text };
            let name = self.fit(&shown.places[index].name, (TEXT, true), chip.width - 24.0)?;
            let at = (chip.x + chip.width / 2.0, chip.y + chip.height / 2.0);
            self.text(body, &name, (TEXT, true), rgb, at, 0.5)?;
            if own {
                let dot = Rect::new(chip.end() - 10.0, chip.y + 5.0, 5.0, 5.0);
                self.round(body, dot, 2.5, if on { theme.bg } else { self.tone }, 1.0)?;
            }
        }
        Ok(Widget::Button)
    }
}
