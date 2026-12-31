//! What's said about a setting or a part of the bar that's pointed at, or that the keyboard is on.

use super::*;
use crate::tip::{self, Tip};
use windows::Win32::{
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
    UI::WindowsAndMessaging::GetWindowRect,
};

/// Something to say about a setting that can't be said on its row.
#[derive(Clone, Debug, PartialEq)]
pub struct Hint {
    pub path: &'static str,
    /// With a line for each line.
    pub text: String,
    /// It can't be changed now, and this is why. It shows greyed then.
    pub off: bool,
}

impl Shown {
    pub fn hint(&self, path: &str) -> Option<&Hint> {
        self.hints.iter().find(|hint| hint.path == path)
    }

    /// Why this setting can't be changed now, if it can't.
    pub fn why_not(&self, path: &str) -> Option<&str> {
        let hint = self.hint(path).filter(|hint| hint.off)?;
        Some(&hint.text)
    }
}

/// How much of a control is left that can't be used.
const GREYED: f32 = 0.35;

impl Builder<'_> {
    /// Where the control of a greyed row goes, which fades all of it.
    pub(super) fn greyed(&self, body: &ContainerVisual) -> Result<ContainerVisual> {
        let faded = self.mover.compositor.CreateContainerVisual()?;
        faded.SetOpacity(GREYED)?;
        body.Children()?.InsertAtTop(&faded)?;
        Ok(faded)
    }
}

impl Panel {
    pub(super) fn is_greyed(&self, target: Target) -> bool {
        let (Target::Row(row) | Target::Option(row, _)) = target else {
            return false;
        };
        let place = self.page.layout.rows.get(row);
        place.is_some_and(|place| self.shown.why_not(place.row.path).is_some())
    }

    /// What's at a point of the window. All of a greyed row is one thing, as it only says why it's greyed.
    pub(super) fn hit(&self, x: f32, y: f32) -> Option<Target> {
        let scroll = self.scroll();
        let hit = self.page.layout.hit(x, y, scroll, self.tall);
        if y < HEADER || y >= self.tall {
            return hit;
        }
        let mut rows = self.page.layout.rows.iter();
        let greyed = rows.position(|place| {
            let there = place.whole.contains(x, y - HEADER + scroll);
            there && self.shown.why_not(place.row.path).is_some()
        });
        greyed.map(Target::Row).or(hit)
    }

    /// What to say now, and about which place on the page.
    pub(super) fn said(&self) -> Option<(String, Rect)> {
        if self.explains() {
            return None;
        }
        if let Some(item) = self.unpinnable {
            let text = "Only what's in the center can be pinned there";
            return Some((text.into(), self.part_on_map(item)?));
        }
        if self.offers_join
            && self.drag.is_none()
            && self.question.is_none()
            && let Some(pair) = self.shown.settings.unjoined()
        {
            return Some((pair.offer(), self.part_on_map(pair.by)?));
        }
        let target = self
            .hover
            .or(self.focus)
            .filter(|_| self.drag.is_none() && self.question.is_none())?;
        let (Target::Row(row) | Target::Option(row, _)) = target else {
            return None;
        };
        let place = self.page.layout.rows.get(row)?;
        let rewind = place.row.path == "colour.hex" && self.shown.is_own();
        if rewind && matches!(target, Target::Option(_, 1)) {
            return Some(("Reset to default".into(), place.options[1]));
        }
        let settings = &self.shown.settings;
        // What's to be said of a part's being on the bar at all is said on the part, also in the box.
        let about = |item: Item| self.shown.hint(settings.show_of(item)?.0);
        if place.row.control == Control::Hidden {
            let (Held::Part(item), rect) = self.on_the_map(Some(target))? else {
                return None;
            };
            return Some((about(item)?.text.clone(), rect));
        }
        if place.row.control != Control::Map {
            let hint = self.shown.hint(place.row.path)?;
            return Some((hint.text.clone(), place.whole));
        }
        let (item, rect) = match (self.on_the_map(Some(target)), target) {
            (Some((Held::Part(item), rect)), _) => (item, rect),
            (None, Target::Row(_)) => {
                // The keyboard is on the picked one.
                let options = (0..place.options.len()).map(|at| Target::Option(row, at));
                let mut parts = options.filter_map(|at| self.on_the_map(Some(at)));
                let (_, rect) = parts.find(|(held, _)| *held == Held::Part(self.picked))?;
                (self.picked, rect)
            }
            _ => return None,
        };
        let mut lines = Vec::new();
        if let Some((_, why)) = self.shown.idle.iter().find(|(other, _)| *other == item) {
            lines.push(format!("{}: {why}", form::item_name(item)));
        }
        lines.extend(about(item).map(|hint| hint.text.clone()));
        lines.extend(settings.pair_of(item).map(|pair| pair.hint(item)));
        (!lines.is_empty()).then(|| (lines.join("\n"), rect))
    }

    fn part_on_map(&self, item: Item) -> Option<Rect> {
        let mut rows = self.page.layout.rows.iter();
        let row = rows.position(|place| place.row.control == Control::Map)?;
        let options = 0..self.page.layout.rows[row].options.len();
        let mut parts = options.filter_map(|at| self.on_the_map(Some(Target::Option(row, at))));
        let found = parts.find(|(held, _)| *held == Held::Part(item))?;
        Some(found.1)
    }

    /// Shows that in a window of its own, for as long as it's about this.
    pub(super) fn hint(&mut self) {
        let said = self.said();
        if self.tip.as_ref().map(|(said, _)| said) == said.as_ref() {
            return;
        }
        self.tip = said.map(|said| {
            // The setting is as usable without it.
            let tip = self.make_tip(&said.0, said.1).ok();
            (said, tip)
        });
    }

    fn make_tip(&self, text: &str, about: Rect) -> Result<Tip> {
        let mut window = RECT::default();
        let mut monitor = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        unsafe {
            GetWindowRect(self.window, &mut window)?;
            let on = MonitorFromWindow(self.window, MONITOR_DEFAULTTONEAREST);
            GetMonitorInfoW(on, &mut monitor).ok()?;
        }
        let px = |length: f32| (length * self.painter.scale) as i32;
        let top = window.top + px(about.y + HEADER - self.scroll());
        let about = RECT {
            left: window.left + px(about.x),
            top,
            right: window.left + px(about.end()),
            bottom: top + px(about.height),
        };
        Tip::new(
            tip::CLASS,
            &self.mover,
            &self.painter,
            &self.shown.theme(),
            text.into(),
            (monitor.rcMonitor, about, (about.left + about.right) / 2),
        )
    }
}
