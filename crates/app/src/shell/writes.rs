//! Flyouts that leave the focus to other programs until someone types in them: what's typed goes to the widget, and so does what
//! happened there. What someone wrote is never logged nor in the status.

use super::{App, Event, flyouts::quiet, held};
use crate::{
    access::Wish,
    clipboard,
    flyout::{Flyout, Input},
    front::Waiting,
    outside::Outside,
    typing,
};
use quartz_core::{
    flyout::{Kind, Part, Role},
    keys::Combo,
    layout::Hit,
    settings::Item,
    widget::{Face, Nudge},
};
use quartz_widget::{Done, Input as Told};
use serde_json::{Value, json};
use windows::Win32::{
    Foundation::POINT,
    UI::{
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::{GetForegroundWindow, WHEEL_DELTA},
    },
};
use windows_core::Result;

#[derive(Default)]
pub struct Writes {
    /// While such a flyout is there.
    outside: Option<Outside>,
    /// A key opened it, so it has the focus as long as it's there.
    keyed: bool,
    /// It just gave the focus back, which isn't someone going elsewhere.
    gave_back: bool,
    /// The space that started to type isn't meant to be typed.
    skips_space: bool,
}

fn combo(key: u16, shift: bool) -> Combo {
    Combo {
        ctrl: held(VK_CONTROL),
        alt: held(VK_MENU),
        shift,
        win: false,
        key,
    }
}

impl App {
    /// The widget whose flyout is open, if it's such a one.
    fn writer(&self) -> Option<Item> {
        match self.open_flyout()?.kind {
            kind @ Kind::Widget(item) if kind.leaves_focus() => Some(item),
            _ => None,
        }
    }

    fn writes(&self) -> bool {
        self.writer()
            .and_then(|item| self.widget(item))
            .is_some_and(|widget| widget.types())
    }

    /// One has just opened.
    pub(super) fn opened_without(&mut self, keyed: bool) {
        (self.writes.keyed, self.writes.gave_back) = (keyed, false);
        self.see();
        if quiet() {
            return;
        }
        let send = (self.send)();
        // Without the focus it wouldn't hear that someone went elsewhere.
        self.writes.outside = Outside::start(move |at| send(Event::Outside(at)));
    }

    /// It closes, whoever closed it.
    pub(super) fn closed_without(&mut self, kind: Kind) {
        self.writes.outside = None;
        if let Kind::Widget(item) = kind {
            self.tell_icon(item, Told::Closed);
            self.recounted |= self.count_widgets();
        }
    }

    /// Someone's there.
    fn see(&mut self) {
        if let Some(item) = self.writer()
            && self.tell_icon(item, Told::Seen) == Done::Redraw
        {
            self.recounted |= self.count_widgets();
            if self.said.is_some() {
                (self.tip, self.announcing) = (None, false);
            }
        }
    }

    /// A button went down somewhere on the screen.
    pub(super) fn clicked_outside(&mut self, at: POINT) -> Result<()> {
        let Some(open) = self.open_flyout().filter(|open| open.kind.leaves_focus()) else {
            return Ok(());
        };
        // With the focus it's told in another way. The bar's own clicks close it or don't.
        let on_bar = self.strips.iter().any(|strip| {
            let mut areas = strip.areas().into_iter();
            strip.clickable
                && areas.any(|area| {
                    (area.left..area.right).contains(&at.x)
                        && (area.top..area.bottom).contains(&at.y)
                })
        });
        if open.before.is_some() || on_bar || open.has(at.x, at.y) {
            return Ok(());
        }
        self.close_flyout(false)
    }

    /// It has the focus only while someone types there, unless a key opened it.
    pub(super) fn hold_the_focus(&mut self) -> Result<()> {
        if self.writer().is_none() {
            return Ok(());
        }
        // The caret is where it's drawn.
        self.show_flyout()?;
        let (typing, keyed) = (self.writes(), self.writes.keyed);
        let Some(open) = self.flyouts.last_mut().filter(|open| open.is_open()) else {
            return Ok(());
        };
        if typing && let Some((at, high)) = open.caret() {
            typing::compose_at(open.window, at, high);
        }
        if quiet() || keyed {
            return Ok(());
        }
        if typing && open.before.is_none() {
            let front = unsafe { GetForegroundWindow() };
            open.before = Waiting::send(front, open.window);
            self.writes.gave_back = false;
            if open.before.is_none() {
                self.files
                    .log("a flyout couldn't take the focus to type in it");
            }
        } else if !typing && let Some(before) = open.before.take() {
            let ours = open.window;
            let had = unsafe { GetForegroundWindow() } == ours;
            if let Some(gone) = before.end(ours) {
                self.impatient = Some(gone);
            }
            self.writes.gave_back = had && unsafe { GetForegroundWindow() } != ours;
        }
        Ok(())
    }

    /// Puts the keyboard on this part, once it's there.
    pub(super) fn go_to(&mut self, id: &str) -> Result<()> {
        self.show_flyout()?;
        let open = self.flyouts.last_mut().filter(|open| open.is_open());
        open.map_or(Ok(()), |open| open.go_to(id))
    }

    fn focused_part(&self) -> Option<Part> {
        self.open_flyout()?.focused().cloned()
    }

    /// Something for the one that types. The clipboard is Quartz's.
    pub(super) fn write(&mut self, input: Told) -> Result<()> {
        let Some(item) = self.writer() else {
            return Ok(());
        };
        let done = self.tell_icon(item, input);
        self.wrote(item, done)
    }

    fn wrote(&mut self, item: Item, done: Done) -> Result<()> {
        let window = self.open_flyout().map(|open| open.window);
        match done {
            Done::GoTo(id) => self.go_to(&id)?,
            Done::Copy(text) => {
                if window.is_some_and(|window| clipboard::put(window, &text)) {
                    self.tell_icon(item, Told::Copied);
                }
            }
            Done::Paste => {
                if let Some(text) = window.and_then(clipboard::text) {
                    let on = self.focused_part();
                    self.tell_icon(
                        item,
                        Told::Letters {
                            text: &text,
                            on: on.as_ref(),
                            all: false,
                        },
                    );
                }
            }
            _ => {}
        }
        self.recounted |= self.count_widgets();
        self.hold_the_focus()
    }

    pub(super) fn write_no_more(&mut self) -> Result<()> {
        if self.writes() {
            self.write(Told::Beside)
        } else {
            Ok(())
        }
    }

    /// What happened on a flyout that only its widget knows what to do with. None if it's for the flyout.
    pub(super) fn typed(&mut self, input: &Input) -> Option<Result<()>> {
        let item = self.writer()?;
        if !matches!(input, Input::Leave | Input::Away | Input::Lost) {
            self.see();
        }
        let done = match input {
            Input::Away if std::mem::take(&mut self.writes.gave_back) => Done::Nothing,
            Input::Letter(' ') if std::mem::take(&mut self.writes.skips_space) => Done::Nothing,
            Input::Letter(letter) => {
                let (on, text) = (self.focused_part(), letter.to_string());
                self.tell_icon(
                    item,
                    Told::Letters {
                        text: &text,
                        on: on.as_ref(),
                        all: false,
                    },
                )
            }
            Input::Key(key, shift) => {
                let (on, typing) = (self.focused_part(), self.writes());
                let combo = combo(*key, *shift);
                match self.tell_icon(
                    item,
                    Told::Press {
                        combo,
                        on: on.as_ref(),
                    },
                ) {
                    Done::Pass if typing => return Some(self.type_on(item, *key, *shift)),
                    Done::Pass => {
                        self.writes.skips_space = VIRTUAL_KEY(*key) == VK_SPACE;
                        return None;
                    }
                    done => done,
                }
            }
            Input::Nudge(way) if self.writes() => {
                let key = match way {
                    Nudge::Back => VK_LEFT,
                    Nudge::On => VK_RIGHT,
                    Nudge::Pin | Nudge::Unpin => return Some(Ok(())),
                };
                let on = self.focused_part();
                let combo = Combo {
                    ctrl: true,
                    ..combo(key.0, held(VK_SHIFT))
                };
                self.tell_icon(
                    item,
                    Told::Press {
                        combo,
                        on: on.as_ref(),
                    },
                )
            }
            Input::Wheel(delta) => {
                let open = self.open_flyout()?;
                let part = open.hovered().and_then(|id| open.sheet().find(id));
                let on = part
                    .filter(|part| matches!(part.role, Role::Edit(_)))?
                    .clone();
                let turned = self.wheel + delta;
                let steps = turned / WHEEL_DELTA as i32;
                let done = self.tell_icon(item, Told::Roll { on: &on, steps });
                if done == Done::Pass {
                    return None;
                }
                self.wheel = turned % WHEEL_DELTA as i32;
                done
            }
            Input::Wish(id, Wish::Write(text)) => {
                let on = self.open_flyout()?.sheet().find(id)?.clone();
                self.tell_icon(
                    item,
                    Told::Letters {
                        text,
                        on: Some(&on),
                        all: true,
                    },
                )
            }
            _ => return None,
        };
        // It's none of its lines that a letter was typed on.
        if done == Done::Pass && matches!(input, Input::Letter(_)) {
            return None;
        }
        Some(self.wrote(item, done))
    }

    /// From one line to the next, which is typed in at once if it's one too.
    fn type_on(&mut self, item: Item, key: u16, shift: bool) -> Result<()> {
        self.show_flyout()?;
        let Some(open) = self.flyouts.last_mut().filter(|open| open.is_open()) else {
            return Ok(());
        };
        open.input(Input::Key(key, shift))?;
        let next = open
            .focused()
            .filter(|part| matches!(part.role, Role::Edit(_)));
        let does = next.and_then(|part| match &part.act {
            Some(quartz_core::flyout::Act::Widget(does)) => Some(does.clone()),
            _ => None,
        });
        let done = does.map(|does| {
            self.tell_icon(
                item,
                Told::Act {
                    does: &does,
                    middle: false,
                },
            )
        });
        self.wrote(item, done.unwrap_or_default())
    }

    /// Leaves out of the status what's written on a flyout, and what's said about it.
    pub(super) fn without_words(&self, status: &mut Value) {
        let runs = |item: Item| {
            let mut faces = self.state.widgets.iter();
            faces.any(|(of, face)| {
                *of == item && matches!(face, Face::Line(line) if line.pill.is_some())
            })
        };
        let on_pill =
            |strip: &super::Strip| matches!(strip.here.hover, Some(Hit::Item(item)) if runs(item));
        let ours = self
            .tip
            .as_ref()
            .is_some_and(|(_, tip)| Some(&tip.text) == self.said.as_ref());
        let widget = self.open_flyout().and_then(|open| match open.kind {
            Kind::Widget(item) => self.widget(item),
            _ => None,
        });
        let is_private = |id: &str| widget.is_some_and(|widget| widget.is_private(id));
        // One about something of its owner's there.
        let theirs = self
            .open_flyout()
            .and_then(Flyout::tip)
            .is_some_and(|(id, ..)| is_private(id));
        if (theirs || ours || self.strips.iter().any(on_pill))
            && let Some(tip) = status["tip"].as_str()
        {
            status["tip"] = json!(format!("{} letters", tip.chars().count()));
        }
        // Not by index: writing through one while there's no flyout would make one up.
        let parts = status
            .get_mut("flyout")
            .and_then(|flyout| flyout.get_mut("parts"))
            .and_then(Value::as_array_mut);
        for part in parts.into_iter().flatten() {
            if is_private(part["id"].as_str().unwrap_or_default()) {
                (part["name"], part["text"]) = (Value::Null, Value::Null);
            }
        }
    }
}
