//! The box under the picture of the bar, with the parts that aren't on it.

use super::*;

pub(super) struct Hidden {
    /// With whether it's held, and only a shadow of it stays.
    chips: Vec<(Item, ContainerVisual, bool)>,
    /// Over the whole box, lit while what's held would be hidden here.
    light: Round,
}

const ICON: f32 = 17.0;
const PAD: f32 = 10.0;

impl Builder<'_> {
    pub(super) fn hidden(
        &self,
        body: &ContainerVisual,
        place: &RowPlace,
        shown: &Shown,
        picked: Item,
    ) -> Result<Widget> {
        let theme = self.theme;
        let light = self.round(body, place.whole, 14.0, self.tone, 0.0)?;
        let items = shown.settings.in_the_box();
        if items.is_empty() {
            let rect = place.control;
            self.text(
                body,
                "Nothing is hidden. Drop a part here to take it off the bar",
                (SMALL + 0.5, false),
                theme.bg.mix(theme.text, 0.68),
                (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0),
                0.5,
            )?;
        }
        let mut chips = Vec::new();
        for (item, rect) in items.into_iter().zip(&place.options) {
            let chip = self.mover.compositor.CreateContainerVisual()?;
            body.Children()?.InsertAtTop(&chip)?;
            self.round(&chip, *rect, 10.0, theme.text, 0.09)?;
            let on = item == picked;
            if on {
                self.outline(&chip, *rect, 0.0, 10.0, self.tone)?;
            }
            let middle = rect.y + rect.height / 2.0;
            let rgb = if on {
                self.tone
            } else {
                theme.bg.mix(theme.text, 0.75)
            };
            let at = (rect.x + PAD, middle - ICON / 2.0);
            self.icon(&chip, item_icon(item), at, ICON, rgb)?;
            let x = PAD + ICON + 7.0;
            let font = (SMALL + 0.5, true);
            let name = self.fit(form::item_name(item), font, rect.width - x - 6.0)?;
            self.text(&chip, &name, font, theme.text, (rect.x + x, middle), 0.0)?;
            chips.push((item, chip, false));
        }
        Ok(Widget::Hidden(Hidden { chips, light }))
    }
}

impl Hidden {
    /// `held` is a part that's dragged, and whether it would be new here.
    pub fn show(&mut self, build: &Builder, held: Option<(Item, bool)>) -> Result<()> {
        for (item, chip, was_away) in &mut self.chips {
            let away = held.is_some_and(|(held, _)| held == *item);
            if away != std::mem::replace(was_away, away) {
                let to = if away { 0.3 } else { 1.0 };
                build.mover.ease(&chip.cast()?, OPACITY, to, 0.15)?;
            }
        }
        let new = held.is_some_and(|(_, new)| new);
        let light = color(build.tone, if new { 0.2 } else { 0.0 });
        self.light.paint(light, build.mover)
    }
}
