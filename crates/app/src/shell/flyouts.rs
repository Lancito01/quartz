//! Opens and closes the flyouts, puts the state on them, and does what's clicked there.

use super::{App, Event, PRETENDING, TIP};
use crate::{
    flyout::{Anchor, Ask, CLOSE, Flyout, Input},
    front::Waiting,
    parts::Pictures,
};
use quartz_core::{
    flyout::{Act, Kind, Look, Sheet},
    layout::Hit,
    settings::Item,
    widget::{Click, PROGRAM},
};
use quartz_platform::icons::Of;
use quartz_widget::Input as Told;
use quartz_widget::Room;
use serde_json::Value;
use std::sync::{Mutex, PoisonError};
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};
use windows_core::Result;

/// The one that closed has faded out.
pub const GONE: usize = 13;

/// Something on the flyout of a widget has gone on by itself.
pub const TICK: usize = 15;

/// One that will open once it's known what goes on it.
#[derive(Debug, PartialEq)]
pub struct Opening {
    pub(super) kind: Kind,
    monitor: String,
    keyed: bool,
}

/// What a click there opens. The middle button never opens anything.
pub fn opens(hit: Hit) -> Option<Kind> {
    match hit {
        Hit::Item(item) if item.widget().is_some_and(|spec| spec.flyout.is_some()) => {
            Some(Kind::Widget(item))
        }
        Hit::Map(_) => Some(Kind::Tiling),
        _ => None,
    }
}

/// Whether tests keep the focus where it is. It takes one that says so for it to move.
pub(super) fn quiet() -> bool {
    match std::env::var("QUARTZ_FLYOUTS") {
        Ok(how) => how != "focus",
        Err(_) => PRETENDING.get() || std::env::var_os("QUARTZ_SETTINGS_MONITOR").is_some(),
    }
}

impl App {
    /// What opens for a section of this bar. For a widget that's one piece with another section it's what that opens.
    pub(super) fn flyout_of(&self, kind: Kind, at: usize) -> Kind {
        let other = || {
            let Kind::Widget(item) = kind else {
                return None;
            };
            let pair = self.settings.pair(self.strips.get(at)?.bar.joined()?)?;
            opens(Hit::Item(pair.other(item))).filter(|_| pair.by == item)
        };
        other().unwrap_or(kind)
    }

    /// Opens the flyout of a section of this bar, or closes it if it's there. One of another section goes away for it.
    pub(super) fn toggle_flyout(&mut self, kind: Kind, at: usize, keyed: bool) -> Result<()> {
        let Some(monitor) = self.strips.get(at).map(|strip| strip.screen.name.clone()) else {
            return Ok(());
        };
        let there = self.open_flyout();
        if there.is_some_and(|open| open.kind == kind && open.anchor.screen.name == monitor) {
            return self.close_flyout(true);
        }
        let wanted = Opening {
            kind,
            monitor,
            keyed,
        };
        if self.opening.take_if(|opening| *opening == wanted).is_none() {
            self.opening = Some(wanted);
            self.sources();
        }
        Ok(())
    }

    /// Opens the one that was asked for, once it's known what goes on it, so that it doesn't grow under the pointer.
    fn open_wanted(&mut self) -> Result<()> {
        let wanted = self.opening.as_ref().map(|opening| opening.kind);
        let widget =
            matches!(wanted, Some(Kind::Widget(of)) if self.widget(of).is_some_and(|w| w.ready()));
        let mut cards = self.cards(wanted).into_iter();
        let widget =
            widget && cards.all(|item| self.widget(item).is_none_or(|widget| widget.ready()));
        let ready = |opening: &mut Opening| match opening.kind {
            Kind::Widget(_) => widget,
            Kind::Tiling => true,
            Kind::Approval => true,
        };
        let Some(Opening {
            kind,
            monitor,
            keyed,
        }) = self.opening.take_if(ready)
        else {
            return Ok(());
        };
        let mut strips = self.strips.iter();
        let at = strips.position(|strip| strip.screen.name == monitor);
        let Some((at, (anchor, island))) = at.and_then(|at| Some((at, self.anchor(kind, at)?)))
        else {
            return Ok(());
        };
        let theme = self.strips[at].bar.theme(island);
        let sheet = self.sheet(kind, &monitor);
        let send = Mutex::new((self.send)());
        let wish = move |id, wish| {
            let send = send.lock().unwrap_or_else(PoisonError::into_inner);
            send(Event::Flyout(Input::Wish(id, wish)));
        };
        let tools = (&self.mover, &self.painter);
        let mut flyout = Flyout::new(
            tools,
            &self.settings,
            theme,
            kind,
            anchor,
            sheet,
            keyed,
            wish,
        )?;
        self.tip = None;
        // Some only have it while someone types there, or if a key opened them.
        if !quiet() && (!kind.leaves_focus() || keyed) {
            // One that opens after another, or while a game waits for the bar, gives the focus back to whoever had it first.
            let first = self.flyouts.last_mut().and_then(|old| old.before.take());
            let first = first.or_else(|| self.waiting.take().map(|(_, waiting)| waiting));
            let now = Waiting::send(unsafe { GetForegroundWindow() }, flyout.window);
            if now.is_none() {
                self.files.log("a flyout opened without the focus");
            }
            flyout.before = first.or(now);
        }
        self.close_flyout(false)?;
        self.flyouts.push(flyout);
        if kind.leaves_focus() {
            self.opened_without(keyed);
        }
        Ok(())
    }

    /// Has what goes on a flyout looked up only while one that shows it is there or about to be.
    fn sources(&mut self) {
        let before = self.faces;
        self.look_at_widgets();
        // The bar was shown already.
        self.recounted |= before != self.faces;
    }

    /// The widgets with a card on this flyout, while they have something to show there.
    pub(super) fn cards(&self, on: Option<Kind>) -> Vec<Item> {
        let takes = matches!(on, Some(Kind::Widget(of)) if self.widget(of).is_some_and(|widget| widget.cards()));
        let all = self.widgets.iter().filter(|_| takes);
        let has = |item: &Item| item.widget().is_some_and(|spec| spec.card);
        all.filter(|one| has(&one.0) && one.1.face().is_some())
            .map(|one| one.0)
            .collect()
    }

    /// Has the widget whose flyout is open go on with it, and wakes up again when something else is to be seen there.
    fn go_on(&mut self) {
        let wait = match self.open_flyout().map(|open| open.kind) {
            Some(Kind::Widget(item)) => self.widget_mut(item).and_then(|widget| widget.going_on()),
            _ => None,
        };
        unsafe {
            match wait {
                Some(wait) => _ = SetTimer(Some(self.window), TICK, wait, None),
                None => _ = KillTimer(Some(self.window), TICK),
            }
        }
    }

    /// Puts the icons of programs among the pictures of a flyout, as far as they're known by now.
    pub(super) fn add_programs(&self, sheet: &mut Sheet, pictures: &mut Pictures) {
        for part in &mut sheet.parts {
            let Look::Badge { icon, .. } = &mut part.look else {
                continue;
            };
            let Some(name) = icon.as_ref().and_then(|key| key.strip_prefix(PROGRAM)) else {
                continue;
            };
            match self.state.icons.get(&Of::Player(name.into())) {
                Some(Some(picture)) => {
                    _ = pictures.insert(quartz_core::widget::program(name), picture.clone())
                }
                _ => *icon = None,
            }
        }
    }

    /// Follows the state: opens what can be opened by now, and puts what's new on what's open.
    pub(super) fn show_flyouts(&mut self) -> Result<()> {
        self.go_on();
        self.ask_about_widgets()?;
        self.open_wanted()?;
        self.show_flyout()?;
        self.sources();
        self.unfold()?;
        Ok(())
    }

    pub(super) fn open_flyout(&self) -> Option<&Flyout> {
        self.flyouts.last().filter(|flyout| flyout.is_open())
    }

    /// With `back`, whoever had the focus before gets it again.
    pub(super) fn close_flyout(&mut self, back: bool) -> Result<()> {
        let Some(flyout) = self.flyouts.last_mut().filter(|flyout| flyout.is_open()) else {
            return Ok(());
        };
        let window = flyout.window;
        let kind = flyout.kind;
        flyout.close()?;
        self.tip = None;
        self.master_dragged = None;
        let before = flyout.before.take().filter(|_| back);
        unsafe { SetTimer(Some(self.window), GONE, (CLOSE * 1000.0) as u32 + 40, None) };
        if let Some(gone) = before.and_then(|before| before.end(window)) {
            self.files
                .log("a game was minimized by a flyout, and brought back");
            self.impatient = Some(gone);
        }
        if kind.leaves_focus() {
            self.closed_without(kind);
        }
        self.let_icons_go();
        Ok(())
    }

    /// Takes away the ones that have faded out.
    pub(super) fn drop_flyouts(&mut self) {
        self.flyouts.retain(|flyout| {
            let since = flyout.closed.map(|closed| closed.elapsed().as_secs_f64());
            since.is_none_or(|since| since < CLOSE)
        });
        if self.flyouts.iter().all(Flyout::is_open) {
            unsafe { _ = KillTimer(Some(self.window), GONE) };
        }
    }

    fn anchor(&self, kind: Kind, at: usize) -> Option<(Anchor, usize)> {
        let strip = self.strips.get(at)?;
        // A key can open it without its section on the bar.
        let there = match kind {
            Kind::Approval => Some(strip.bar.warning_anchor()?),
            Kind::Widget(item) => strip.bar.anchor(item, false),
            // From the map, or from what it would be beside.
            Kind::Tiling => {
                let rows = &strip.bar.places().tabs;
                let row = rows.iter().find(|row| row.1.map.is_some()).or(rows.first());
                row.and_then(|row| strip.bar.anchor(row.0, true))
            }
        };
        let (island, sides, middle) = there.or_else(|| {
            let spots = strip.bar.spots();
            let (island, rect) = spots.get(spots.len() / 2)?;
            let middle = (rect.left + rect.right) / 2;
            Some((*island, (rect.top, rect.bottom), middle))
        })?;
        let anchor = Anchor {
            screen: strip.screen.clone(),
            island: sides,
            middle,
        };
        Some((anchor, island))
    }

    fn sheet(&self, kind: Kind, monitor: &str) -> (Sheet, Pictures) {
        let rem = self.settings.theme.font_size;
        match kind {
            Kind::Widget(item) => {
                let Some(widget) = self.widget(item) else {
                    return Default::default();
                };
                let others = self.cards(Some(kind));
                let card = |item: &Item| {
                    let mut card = self.widget(*item)?.card(rem)?;
                    for part in &mut card.parts {
                        if let Some(Act::Widget(does)) = &mut part.act {
                            part.act = Some(Act::Of(*item, std::mem::take(does)));
                        }
                    }
                    Some(card)
                };
                let cards: Vec<_> = others.iter().filter_map(card).collect();
                let strip = self
                    .strips
                    .iter()
                    .find(|strip| strip.screen.name == monitor);
                let width = strip.map_or(f32::MAX, |strip| {
                    let work = strip.screen.work;
                    (work.right - work.left) as f32 / strip.screen.scale - 40.0
                });
                let mut sheet = widget.sheet_on(Room {
                    rem,
                    width,
                    cards: &cards,
                });
                let theirs = others
                    .iter()
                    .filter_map(|item| self.widget(*item))
                    .flat_map(|widget| widget.pictures());
                let mut pictures = widget.pictures().into_iter().chain(theirs).collect();
                self.add_programs(&mut sheet, &mut pictures);
                (sheet, pictures)
            }
            Kind::Tiling => (self.tiling_sheet(monitor), Pictures::default()),
            Kind::Approval => (self.approval_sheet(), Pictures::default()),
        }
    }

    /// Puts the state on the one that's open. It stays where it is while the bar moves, unless that's built again.
    pub(super) fn show_flyout(&mut self) -> Result<()> {
        let Some(open) = self.open_flyout() else {
            return Ok(());
        };
        let (kind, anchor) = (open.kind, open.anchor.clone());
        let mut strips = self.strips.iter();
        let at = strips.position(|strip| strip.screen.name == anchor.screen.name);
        let Some((at, (now, island))) = at.and_then(|at| Some((at, self.anchor(kind, at)?))) else {
            return self.close_flyout(true);
        };
        let still = (now.screen == anchor.screen) && now.island == anchor.island;
        let anchor = if still { anchor } else { now };
        let theme = self.strips[at].bar.theme(island);
        let sheet = self.sheet(kind, &anchor.screen.name);
        if let Some(open) = self.flyouts.last_mut() {
            open.update(&self.settings, theme, anchor, sheet)?;
        }
        Ok(())
    }

    /// Something happened on one, or a program asks for it without knowing the window.
    pub(super) fn flyout_input(&mut self, window: HWND, input: Input) -> Result<()> {
        let ours = |open: &Flyout| [open.window, self.window].contains(&window);
        if !self.open_flyout().is_some_and(ours) {
            return Ok(());
        }
        if let Some(done) = self.typed(&input) {
            return done;
        }
        let Some(open) = self.flyouts.last_mut() else {
            return Ok(());
        };
        let on = open.tip().map(|(id, ..)| id.to_owned());
        let down = matches!(input, Input::Down(..));
        let ask = open.input(input)?;
        // Another tip has to be waited for again.
        let now = open.tip().map(|(id, ..)| id.to_owned());
        if now != on {
            self.tip = None;
            self.rest(now.is_some());
            let icon = now
                .as_deref()
                .and_then(|id| self.open_flyout()?.icon_of(id));
            if let Some(key) = icon {
                self.click_on_sheet(&key, Click::Hover);
            }
        }
        // Moving over it changes nothing of what's on it, and one that's carried is shown by itself.
        let used = ask.is_some() && !matches!(ask, Some(Ask::Carry(..)));
        match ask {
            Some(Ask::Close(back)) => self.close_flyout(back)?,
            Some(Ask::Do(act)) => self.act_on(act),
            Some(Ask::Middle(Act::Widget(does))) => {
                self.use_widget(Told::Act {
                    does: &does,
                    middle: true,
                });
            }
            Some(Ask::Middle(_)) => {}
            Some(Ask::Set(act, value, done)) => self.set_on(act, value, done),
            Some(Ask::Point(Act::Widget(does), x, y, done)) => {
                self.use_widget(Told::Point {
                    does: &does,
                    x,
                    y,
                    done,
                });
            }
            // Only widgets have discs.
            Some(Ask::Point(..)) => {}
            Some(Ask::Click(key, click)) => self.click_on_sheet(&key, click),
            Some(Ask::Nudge(key, way)) => self.nudge_icon(&key, way)?,
            Some(Ask::Carry(key, at)) => self.carry_icon(&key, at)?,
            Some(Ask::Page(by)) => self.use_widget(Told::Page(by)),
            Some(Ask::Place(Act::Widget(does), letter, extends)) => {
                self.write(Told::Place {
                    does: &does,
                    letter,
                    extends,
                })?;
            }
            Some(Ask::Word(Act::Widget(does), letter)) => self.write(Told::Word {
                does: &does,
                letter,
            })?,
            Some(Ask::Place(..) | Ask::Word(..)) => {}
            Some(Ask::Drop) => self.drop_icon(true)?,
            Some(Ask::Back) => self.drop_icon(false)?,
            // A click beside everything is done with typing.
            None if down
                && self
                    .open_flyout()
                    .is_some_and(|open| open.hovered().is_none()) =>
            {
                self.write_no_more()?
            }
            None => {}
        }
        if used { self.hold_the_focus() } else { Ok(()) }
    }

    /// Something was done on the flyout of a widget, which is the one that's open.
    fn use_widget(&mut self, input: Told) {
        if let Some(Kind::Widget(item)) = self.open_flyout().map(|open| open.kind) {
            self.widget_input(item, input);
        }
    }

    /// In a test it's only written down, and shows as if it were done.
    fn act_on(&mut self, act: Act) {
        match act {
            Act::Widget(key)
                if self
                    .open_flyout()
                    .is_some_and(|open| open.icon_place(&key).is_some()) =>
            {
                self.click_on_sheet(&key, Click::Key);
            }
            Act::Allow(name, allow) => self.answer_widget(&name, allow),
            Act::Of(item, does) => self.widget_input(
                item,
                Told::Act {
                    does: &does,
                    middle: false,
                },
            ),
            Act::Layout(_)
            | Act::TileHere(_)
            | Act::Tiling
            | Act::ResetWindows
            | Act::UseDefault
            | Act::TilingSettings => self.act_on_tiling(act),
            Act::Widget(does) => self.use_widget(Told::Act {
                does: &does,
                middle: false,
            }),
            Act::MasterSize => {}
        }
    }

    fn set_on(&mut self, act: Act, value: f32, done: bool) {
        if act == Act::MasterSize {
            return self.set_master_size(value, done);
        }
        if let Act::Widget(does) = &act {
            self.use_widget(Told::Slide { does, value, done });
        }
    }

    /// Says what a button with only a sign on it does.
    pub(super) fn show_flyout_tip(&mut self) -> Result<()> {
        let said = self
            .open_flyout()
            .and_then(|open| Some((open, open.tip()?)));
        let Some((open, (_, text, place))) = said else {
            self.tip = None;
            return Ok(());
        };
        if self.tip.as_ref().is_none_or(|(_, tip)| tip.text != text) {
            let tip = open.show_tip(TIP, text.into(), place)?;
            self.tip = Some((open.anchor.screen.name.clone(), tip));
        }
        Ok(())
    }

    pub(super) fn report_flyout(&self) -> Option<Value> {
        self.open_flyout().map(Flyout::report)
    }
}
