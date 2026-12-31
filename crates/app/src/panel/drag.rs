//! Parts and groups held by the pointer, between the picture of the bar and the box of hidden parts, and the same by keys.

use super::*;
use quartz_core::{
    hidden::seen,
    panel::{Drops, PART},
};

/// What's held, and where.
pub(super) struct Drag {
    held: Held,
    width: f32,
    /// From its top left to the pointer.
    grab: (f32, f32),
    start: (f32, f32),
    /// Where the pointer was last.
    at: (f32, f32),
    /// Where it would go if it were let go now. None until it has moved enough to be more than a click.
    pub over: Option<Over>,
    /// The places there are for it on the bar, once it has moved that much.
    drops: Option<Drops>,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Over {
    /// The place on the bar with this number.
    Bar(usize),
    /// Somewhere that changes nothing.
    Nowhere,
    /// It would be hidden, or stay it.
    Hidden,
}

impl Drag {
    /// What the bar would be, and what's held there, if it's over the bar.
    pub(super) fn to(&self) -> Option<&(Arrangement, Held)> {
        match self.over? {
            Over::Bar(number) => Some(self.drops.as_ref()?.get(number)),
            _ => None,
        }
    }
}

impl Panel {
    pub(super) fn place_of(&self, control: Control) -> Option<&RowPlace> {
        let mut rows = self.page.layout.rows.iter();
        rows.find(|place| place.row.control == control)
    }

    /// The part or group a target stands for, on the picture of the bar or in the box of hidden ones.
    pub(super) fn on_the_map(&self, target: Option<Target>) -> Option<(Held, Rect)> {
        self.held_on_the_map(target, false)
    }

    /// `whole` is whether two that are joined are one thing.
    fn held_on_the_map(&self, target: Option<Target>, whole: bool) -> Option<(Held, Rect)> {
        let Some(Target::Option(row, option)) = target else {
            return None;
        };
        let settings = &self.shown.settings;
        let place = self.page.layout.rows.get(row)?;
        let rect = *place.options.get(option)?;
        match place.row.control {
            Control::Hidden => Some((Held::Part(*settings.in_the_box().get(option)?), rect)),
            Control::Map => {
                let items = seen(&settings.arrangement, &settings.hidden()).concat();
                let joined = settings.joined();
                let held = match items.get(option) {
                    // Both are held by either of them, with the place of the one that's pointed at.
                    Some(item) => match joined.filter(|pair| pair.contains(item)) {
                        Some(pair) if whole => Held::Pair(pair),
                        _ => Held::Part(*item),
                    },
                    None => Held::Group(option - items.len()),
                };
                let rect = match held {
                    Held::Pair(pair) => {
                        let first = items.iter().position(|item| *item == pair[0])?;
                        let (first, last) = (place.options[first], place.options[first + 1]);
                        Rect::new(first.x, first.y, last.end() - first.x, first.height)
                    }
                    _ => rect,
                };
                Some((held, rect))
            }
            _ => None,
        }
    }

    /// The height on the page of one in the window.
    fn on_page(&self, y: f32) -> f32 {
        y - HEADER + self.scroll()
    }

    pub(super) fn grab(&mut self, (x, y): (f32, f32)) {
        let Some((held, rect)) = self.held_on_the_map(self.pressed, true) else {
            return;
        };
        let hidden = matches!(held, Held::Part(item) if self.shown.settings.is_hidden(item));
        // One from the box becomes what it is on the bar, around the pointer.
        let (width, grab) = if hidden {
            (PART, (PART / 2.0, PART / 2.0))
        } else {
            (rect.width, (x - rect.x, self.on_page(y) - rect.y))
        };
        self.drag = Some(Drag {
            held,
            width,
            grab,
            start: (x, y),
            at: (x, y),
            over: None,
            drops: None,
        });
    }

    pub(super) fn drag_to(&mut self, (x, y): (f32, f32)) -> Result<()> {
        const ENOUGH: f32 = 4.0;
        /// How far under the picture still counts as on it.
        const NEAR: f32 = 8.0;
        let Some(mut drag) = self.drag.take() else {
            return Ok(());
        };
        let before = drag.over;
        let far = (x - drag.start.0).hypot(y - drag.start.1) >= ENOUGH;
        let places = self
            .place_of(Control::Map)
            .zip(self.place_of(Control::Hidden));
        if let Some((bar, hidden)) = places.filter(|_| far || before.is_some()) {
            drag.at = (x, y);
            let settings = &self.shown.settings;
            let y = self.on_page(y);
            let away = |item: Item| {
                let from_there = settings.is_hidden(item);
                let can = settings.show_of(item).is_some();
                let past = from_there && y > bar.control.bottom() + NEAR;
                can && (past || hidden.whole.contains(x, y))
            };
            drag.over = Some(match drag.held {
                Held::Part(item) if away(item) => Over::Hidden,
                // Some are always there. One of those goes back, and so does what's joined with it.
                Held::Part(_) | Held::Pair(_) if hidden.whole.contains(x, y) => Over::Nowhere,
                held => {
                    let middle = x - drag.grab.0 + drag.width / 2.0;
                    let drops = drag.drops.get_or_insert_with(|| {
                        let mut others = settings.hidden();
                        others.retain(|item| held != Held::Part(*item));
                        let joined = settings.joined();
                        Drops::new(&settings.arrangement, &others, held, joined, bar.control)
                    });
                    Over::Bar(drops.at(middle))
                }
            });
        }
        let over = drag.over;
        self.drag = Some(drag);
        if over.is_none() {
            return Ok(());
        }
        if self.hover.take().is_some() {
            self.mark()?;
        }
        if over != before {
            return self.show_map();
        }
        // Most moves change nothing else, and they come a thousand times a second.
        if let (Some(mut map), Some(at)) = (self.page.map.take(), self.held_at()) {
            let carried = map.carry(&self.builder(), at);
            self.page.map = Some(map);
            carried?;
        }
        Ok(())
    }

    /// Where the top left of what's held is, on the page.
    fn held_at(&self) -> Option<(f32, f32)> {
        let drag = self.drag.as_ref().filter(|drag| drag.over.is_some())?;
        let (x, y) = drag.at;
        Some((x - drag.grab.0, self.on_page(y) - drag.grab.1))
    }

    /// Lets go of what's held. `hit` is what's under it, and `pressed` was when it was taken.
    pub(super) fn drop_held(
        &mut self,
        drag: Drag,
        hit: Option<Target>,
        pressed: Option<Target>,
    ) -> Result<Option<Ask>> {
        let settings = &self.shown.settings;
        let now = &settings.arrangement;
        let to = drag.to().map(|(to, _)| to).filter(|to| !to.is_like(now));
        let path = match drag.held {
            Held::Part(item) => settings.show_of(item).map(|(path, _)| path),
            Held::Pair(_) | Held::Group(_) => None,
        };
        let was_hidden = matches!(drag.held, Held::Part(item) if settings.is_hidden(item));
        match (drag.over, drag.held) {
            (None, Held::Part(item)) if hit == pressed => self.pick(item)?,
            (None, Held::Pair(_)) if hit == pressed => {
                if let Some((Held::Part(item), _)) = self.on_the_map(hit) {
                    self.pick(item)?;
                }
            }
            (None, _) => {}
            (Some(Over::Hidden), _) if !was_hidden => {
                return Ok(path.map(|path| Ask::Set(path, json!(false))));
            }
            // One that can't work stays where it is.
            (Some(Over::Bar(_)), _)
                if was_hidden && path.is_some_and(|path| self.shown.why_not(path).is_some()) =>
            {
                self.show_map()?
            }
            (Some(Over::Bar(_)), _) if was_hidden => {
                let moved = to.map(|to| ("arrangement", json!(to)));
                let again = match drag.held {
                    Held::Part(_) => json!(true),
                    Held::Pair(_) | Held::Group(_) => Value::Null,
                };
                let shows = path.map(|path| (path, again));
                return Ok(Some(Ask::SetAll(moved.into_iter().chain(shows).collect())));
            }
            (Some(Over::Bar(_)), _) if to.is_some() => {
                return Ok(to.map(|to| Ask::Set("arrangement", json!(to))));
            }
            _ => self.show_map()?,
        }
        Ok(None)
    }

    /// Shows the bar as it's set, or as it would be with what's held.
    pub(super) fn show_map(&mut self) -> Result<()> {
        let Some(mut map) = self.page.map.take() else {
            return Ok(());
        };
        let mut widgets = std::mem::take(&mut self.page.widgets);
        let settings = &self.shown.settings;
        let mut hidden = settings.hidden();
        let mut lifted = None;
        let drag = self.drag.as_ref().filter(|drag| drag.over.is_some());
        let (arrangement, held) = match drag.map(|drag| (drag.to(), drag.held)) {
            Some((Some((to, held)), _)) => {
                if let Held::Part(item) = held {
                    lifted = hidden.contains(item).then_some((*item, false));
                    hidden.retain(|other| other != item);
                }
                (to, Some(*held))
            }
            Some((None, held)) => {
                if let Held::Part(item) = held
                    && drag.is_some_and(|drag| drag.over == Some(Over::Hidden))
                {
                    let new = !hidden.contains(&item);
                    lifted = Some((item, new));
                    hidden.extend(new.then_some(item));
                }
                (&settings.arrangement, Some(held))
            }
            None => (&settings.arrangement, None),
        };
        let idle: Vec<Item> = self.shown.idle.iter().map(|(item, _)| *item).collect();
        let build = self.builder();
        let look = Look {
            arrangement,
            hidden: &hidden,
            idle: &idle,
            picked: self.picked,
            joined: settings.joined(),
            pinned: settings.pinned(),
            held: held.zip(self.held_at()),
        };
        let mut result = map.show(&build, &look);
        for widget in &mut widgets {
            if let Widget::Hidden(there) = widget {
                result = result.and_then(|()| there.show(&build, lifted));
            }
        }
        self.page.widgets = widgets;
        self.page.map = Some(map);
        result
    }

    /// Shows the settings of a part.
    pub(super) fn pick(&mut self, item: Item) -> Result<()> {
        if item != self.picked {
            self.picked = item;
            self.show_map()?;
            self.refill()?;
        }
        Ok(())
    }

    fn focused(&self, control: Control) -> bool {
        matches!(self.focus, Some(Target::Row(row) | Target::Option(row, _))
            if self.page.layout.rows[row].row.control == control)
    }

    /// What a key does on the picture of the bar or in the box, unless it does what it does everywhere.
    pub(super) fn map_key(
        &mut self,
        key: VIRTUAL_KEY,
        combo: Combo,
    ) -> Option<Result<Option<Ask>>> {
        if self.focused(Control::Hidden) {
            return self.hidden_key(key);
        }
        if !self.focused(Control::Map) {
            return None;
        }
        let settings = &self.shown.settings;
        let items = seen(&settings.arrangement, &settings.hidden()).concat();
        let now = items.iter().position(|item| *item == self.picked);
        match key {
            VK_LEFT | VK_RIGHT => {
                let on = key == VK_RIGHT;
                if combo.ctrl {
                    // Hidden ones stay where they are.
                    now?;
                    let to = if combo.shift {
                        settings.group_nudged(self.picked, on)
                    } else {
                        settings.nudged(self.picked, on)
                    };
                    let moved = to != settings.arrangement;
                    return Some(Ok(moved.then(|| Ask::Set("arrangement", json!(to)))));
                }
                let next = match now {
                    None => 0,
                    Some(now) if on => (now + 1).min(items.len() - 1),
                    Some(now) => now.saturating_sub(1),
                };
                let item = *items.get(next)?;
                Some(self.pick(item).map(|()| None))
            }
            VK_P if !combo.ctrl => {
                now?;
                Some(Ok(self.pin_asked(self.picked)))
            }
            VK_DELETE | VK_BACK => {
                now?;
                let (path, _) = settings.show_of(self.picked)?;
                Some(Ok(Some(Ask::Set(path, json!(false)))))
            }
            _ => None,
        }
    }

    fn hidden_key(&mut self, key: VIRTUAL_KEY) -> Option<Result<Option<Ask>>> {
        let (row, now) = match self.focus? {
            Target::Option(row, option) => (row, option),
            Target::Row(row) => (row, 0),
            _ => return None,
        };
        let hidden = self.shown.settings.in_the_box();
        let columns = tiles(&Control::Hidden).map_or(1, |(columns, ..)| columns);
        let next = match key {
            VK_SPACE | VK_RETURN => return Some(Ok(self.unhide(*hidden.get(now)?))),
            VK_LEFT => now.checked_sub(1),
            VK_RIGHT => Some(now + 1),
            VK_UP => now.checked_sub(columns),
            VK_DOWN => Some(now + columns),
            _ => return None,
        };
        let next = next.filter(|next| *next < hidden.len()).unwrap_or(now);
        self.focus = Some(Target::Option(row, next));
        let item = *hidden.get(next)?;
        // It's marked again with the rows, if there are others now.
        let marked = item == self.picked;
        Some(self.pick(item).and_then(|()| {
            if marked {
                self.mark()?;
            }
            Ok(None)
        }))
    }

    /// Pins one to the center or lets it go, and says why if it can't be.
    pub(super) fn pin_asked(&mut self, item: Item) -> Option<Ask> {
        let settings = &self.shown.settings;
        if settings.is_hidden(item) {
            return None;
        }
        let to = settings.pin_switched(item);
        self.unpinnable = to.is_none().then_some(item);
        self.hint();
        to.map(|to| Ask::Set("bar.pinToCenter", to))
    }

    /// Puts a hidden part back on the bar, where it was.
    pub(super) fn unhide(&self, item: Item) -> Option<Ask> {
        let (path, _) = self.shown.settings.show_of(item)?;
        self.shown
            .why_not(path)
            .is_none()
            .then(|| Ask::Set(path, json!(true)))
    }
}
