//! The small pictures a widget can have on the bar and its flyout: what's done to them goes to the widget, and their names
//! can be left out of the status.

use super::{App, PRETENDING};
use crate::{bar::Pictures, flyout::Input, strip::Strip};
use quartz_core::{
    flyout::Kind,
    layout::Hit,
    settings::Item,
    widget::{Click, Face, Nudge},
};
use quartz_widget::{Done, Input as Told};
use serde_json::{Value, json};
use windows::Win32::{
    Foundation::{POINT, RECT},
    UI::WindowsAndMessaging::GetCursorPos,
};
use windows_core::Result;

impl App {
    /// What someone did to a picture on the bar, by its place there.
    pub(super) fn click_pin(&mut self, strip: usize, item: Item, at: usize, click: Click) {
        let face = self.state.widgets.iter().find(|one| one.0 == item);
        let key = face.and_then(|(_, face)| match face {
            Face::Icons { icons } => icons.get(at).map(|icon| icon.key.clone()),
            _ => None,
        });
        let place = self
            .strips
            .get(strip)
            .and_then(|strip| strip.bar.pin_place(item, at));
        if let Some((key, place)) = key.zip(place) {
            self.click_icon(item, &key, click, place);
        }
    }

    pub(super) fn click_icon(&mut self, item: Item, key: &str, click: Click, place: RECT) {
        let middle = (
            (place.left + place.right) / 2,
            (place.top + place.bottom) / 2,
        );
        // Where the pointer is, if it's there, or where someone sees the icon who uses the keyboard.
        let by_key = matches!(click, Click::Key | Click::Menu) || PRETENDING.get();
        let mut pointer = POINT::default();
        unsafe { _ = GetCursorPos(&mut pointer) };
        let within = (place.left..place.right).contains(&pointer.x)
            && (place.top..place.bottom).contains(&pointer.y);
        let at = if !by_key && within {
            (pointer.x, pointer.y)
        } else {
            middle
        };
        if click != Click::Hover {
            self.tip = None;
        }
        let place = [place.left, place.top, place.right, place.bottom];
        self.tell_icon(
            item,
            Told::Icon {
                key,
                click,
                at,
                place,
            },
        );
    }

    /// The same on the flyout.
    pub(super) fn click_on_sheet(&mut self, key: &str, click: Click) {
        let Some(open) = self.open_flyout() else {
            return;
        };
        if let (Kind::Widget(item), Some(place)) = (open.kind, open.icon_place(key)) {
            self.click_icon(item, key, click, place);
        }
    }

    /// An icon on the open flyout is carried, let go or moved by keys.
    pub(super) fn move_icon(&mut self, input: Told) -> Result<()> {
        let Some(Kind::Widget(item)) = self.open_flyout().map(|open| open.kind) else {
            return Ok(());
        };
        match self.tell_icon(item, input) {
            Done::Nothing => return Ok(()),
            Done::SetAll(changes) => self.set_of_lists(item, changes),
            Done::GoTo(id) => return self.go_to(&id),
            _ => {}
        }
        self.show_flyout()
    }

    pub(super) fn carry_icon(&mut self, key: &str, at: (f32, f32)) -> Result<()> {
        self.move_icon(Told::Carry { key, at })
    }

    pub(super) fn drop_icon(&mut self, stays: bool) -> Result<()> {
        self.move_icon(Told::Drop { stays })
    }

    pub(super) fn nudge_icon(&mut self, key: &str, way: Nudge) -> Result<()> {
        self.move_icon(Told::Nudge { key, way })
    }

    /// Whatever was carried stays where it was, as its flyout is gone.
    pub(super) fn let_icons_go(&mut self) {
        let all: Vec<Item> = self.widgets.iter().map(|one| one.0).collect();
        for item in all
            .into_iter()
            .filter(|item| item.widget().is_some_and(|spec| spec.icons))
        {
            self.tell_icon(item, Told::Drop { stays: false });
        }
    }

    /// Has what opens a flyout of pictures show whether it's open.
    pub(super) fn unfold(&mut self) -> Result<()> {
        let open = self.open_flyout().and_then(|open| match open.kind {
            Kind::Widget(item) if item.widget().is_some_and(|spec| spec.icons) => {
                Some((item, open.anchor.screen.name.clone()))
            }
            _ => None,
        });
        for strip in &mut self.strips {
            let unfolded = open
                .as_ref()
                .filter(|one| one.1 == strip.screen.name)
                .map(|one| one.0);
            if std::mem::replace(&mut strip.here.unfolded, unfolded) != unfolded {
                strip.refresh(&self.state)?;
            }
        }
        Ok(())
    }

    /// Whether this is an icon on its way, for which nothing but the flyout has to be looked at.
    pub(super) fn is_carrying(&self, input: &Input) -> bool {
        matches!(input, Input::Move(..))
            && self
                .open_flyout()
                .is_some_and(crate::flyout::Flyout::is_carrying)
    }

    /// Puts on the bar and the flyout the pictures the widgets have now. Whether they're others.
    pub(super) fn count_pictures(&mut self) -> bool {
        let pictures: Pictures = self
            .widgets
            .iter()
            .flat_map(|one| one.1.pictures())
            .collect();
        let other = pictures.len() != self.state.pictures.len()
            || pictures
                .keys()
                .any(|key| !self.state.pictures.contains_key(key));
        if other {
            self.state.pictures = pictures;
        }
        other
    }

    /// Leaves out what the owner's own icons are called and say, as the status is read by others too.
    pub(super) fn without_names(&self, status: &mut Value) {
        for (item, widget) in &self.widgets {
            if !widget.private_names() {
                continue;
            }
            let on_pin =
                |strip: &Strip| matches!(strip.here.hover, Some(Hit::Icon(of, _)) if of == *item);
            let on_icon = self
                .open_flyout()
                .is_some_and(|open| open.kind == Kind::Widget(*item));
            if on_icon || self.strips.iter().any(on_pin) {
                status["tip"] = Value::Null;
            }
            let number = |icons: Option<&mut Vec<Value>>| {
                for (at, icon) in icons.into_iter().flatten().enumerate() {
                    icon[0] = json!(at);
                }
            };
            let name = item.name();
            number(status[name].as_array_mut());
            for bar in status["bars"].as_array_mut().into_iter().flatten() {
                number(bar[name].as_array_mut());
            }
            if !on_icon {
                continue;
            }
            for of in ["focus", "carried"] {
                status["flyout"][of] = Value::Null;
            }
            // Not by index: writing through one while there's no flyout would make one up.
            let parts = status
                .get_mut("flyout")
                .and_then(|flyout| flyout.get_mut("parts"))
                .and_then(Value::as_array_mut);
            for (at, part) in parts.into_iter().flatten().enumerate() {
                let open = self.open_flyout();
                if part["id"]
                    .as_str()
                    .is_some_and(|id| open.is_some_and(|open| open.icon_of(id).is_some()))
                {
                    *part = json!({"id": format!("icon {at}"), "place": part["place"]});
                }
            }
        }
    }
}
