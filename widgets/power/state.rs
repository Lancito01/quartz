//! Locking, sleeping, signing out, restarting and shutting down: each takes a second click, and the last two a wait that can
//! be cancelled. Times are seconds of a clock that also goes on while the PC sleeps, and that nobody can set.

use quartz_widget::{
    Host, Rect,
    flyout::{Ink, Look, Part, Plate, Role, Sheet, Sign},
    lay::{BIG, Column, NEAR, PAD, SMALL, aligned, bold, part, press, text},
};

/// How long the second click is waited for.
pub const CONFIRM: f64 = 3.0;
/// One that comes sooner than this is the rest of a double click, and counts as a first one.
pub const SOONEST: f64 = 0.5;
/// This long after its time it isn't done any more: the PC slept, or was too busy.
pub const LATE: f64 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Lock,
    Sleep,
    SignOut,
    Restart,
    ShutDown,
    /// Only this program.
    Quit,
}

impl Action {
    pub const ALL: [Self; 6] = [
        Self::Lock,
        Self::Sleep,
        Self::SignOut,
        Self::Restart,
        Self::ShutDown,
        Self::Quit,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Lock => "Lock",
            Self::Sleep => "Sleep",
            Self::SignOut => "Sign out",
            Self::Restart => "Restart",
            Self::ShutDown => "Shut down",
            Self::Quit => "Quit Quartz",
        }
    }

    /// While it's waited for.
    fn coming(self) -> &'static str {
        match self {
            Self::Lock => "Locking",
            Self::Sleep => "Sleeping",
            Self::SignOut => "Signing out",
            Self::Restart => "Restarting",
            Self::ShutDown => "Shutting down",
            Self::Quit => "Quitting",
        }
    }

    fn sign(self) -> Sign {
        match self {
            Self::Lock => Sign::Lock,
            Self::Sleep => Sign::Moon,
            Self::SignOut => Sign::Leave,
            Self::Restart => Sign::Restart,
            Self::ShutDown => Sign::Power,
            Self::Quit => Sign::Close,
        }
    }

    fn waits(self) -> bool {
        matches!(self, Self::Restart | Self::ShutDown)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Pending {
    action: Action,
    due: f64,
    wait: f64,
}

/// What was clicked, and what's coming.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Power {
    /// Clicked once, and when.
    armed: Option<(Action, f64)>,
    pending: Option<Pending>,
    /// Why the last one didn't happen.
    pub problem: Option<String>,
}

impl Power {
    /// Someone clicked it. Gives what to do right now.
    pub fn choose(&mut self, action: Action, now: f64, delay: f64) -> Option<Action> {
        self.problem = None;
        let since = self
            .armed
            .filter(|(armed, _)| *armed == action)
            .map(|(_, at)| now - at);
        if !since.is_some_and(|since| (SOONEST..CONFIRM).contains(&since)) {
            self.armed = Some((action, now));
            return None;
        }
        self.armed = None;
        if !action.waits() {
            return Some(action);
        }
        self.pending = None;
        if delay <= 0.0 {
            return Some(action);
        }
        self.pending = Some(Pending {
            action,
            due: now + delay,
            wait: delay,
        });
        None
    }

    /// Nothing is clicked once any more, as when the flyout closes.
    pub fn disarm(&mut self) {
        self.armed = None;
    }

    pub fn cancel(&mut self) {
        self.pending = None;
    }

    /// Time went by, or the PC `woke`. Gives what to do right now, once.
    pub fn go_on(&mut self, now: f64, woke: bool) -> Option<Action> {
        self.armed
            .take_if(|(_, at)| !(0.0..CONFIRM).contains(&(now - *at)));
        let Pending { action, due, .. } = self.pending.take_if(|pending| pending.due <= now)?;
        if woke || now - due > LATE {
            let name = action.name().to_lowercase();
            self.problem = Some(format!("Too late to {name}, so it was cancelled"));
            return None;
        }
        Some(action)
    }

    /// How long until `go_on` has something to do, or the time that's left shows another second. None while there's nothing.
    pub fn wait(&self, now: f64) -> Option<f64> {
        let armed = self.armed.map(|(_, at)| at + CONFIRM - now);
        let pending = self.pending.map(|Pending { due, .. }| {
            let left = due - now;
            left - (left.ceil() - 1.0).max(0.0)
        });
        let least = armed.into_iter().chain(pending).reduce(f64::min)?;
        Some(least.max(0.0))
    }

    /// What's coming, in how many seconds, and which part of its wait that is.
    pub fn coming(&self, now: f64) -> Option<(Action, u32, f32)> {
        self.pending.map(|Pending { action, due, wait }| {
            let left = (due - now).clamp(0.0, wait).ceil();
            (action, left as u32, (left / wait.max(1.0)).min(1.0) as f32)
        })
    }

    pub fn armed(&self) -> Option<Action> {
        self.armed.map(|(action, _)| action)
    }

    /// Like `Shutting down`, for the bar.
    pub fn says(&self) -> Option<&'static str> {
        self.pending.map(|pending| pending.action.coming())
    }

    pub fn sheet(&self, now: f64, rem: f32) -> Sheet {
        let mut column = Column::new(rem);
        if let Some((action, left, _)) = self.coming(now) {
            coming(&mut column, action, left);
            column.apart();
        }
        if let Some(problem) = &self.problem {
            failed(&mut column, problem);
            column.apart();
        }
        for action in Action::ALL {
            row(&mut column, action, self.armed() == Some(action));
        }
        column.end()
    }
}

/// What the way out of a wait does. The rows do their action's name.
pub const CANCEL: &str = "cancel";

const SIGN: f32 = 2.0;

/// `1:05`, or with hours in front.
fn clock(seconds: u32) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match hours {
        0 => format!("{minutes}:{seconds:02}"),
        _ => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}

/// What's coming, how long that takes, and the way out of it.
fn coming(column: &mut Column, action: Action, left: u32) {
    const HEIGHT: f32 = 4.6;
    const SIZE: (f32, f32) = (6.0, 2.2);
    let rem = column.rem;
    let tile = column.tile(HEIGHT * rem, NEAR);
    column.put(part("coming tile", tile, Look::Tile { lit: true }));
    let (words, time) = (format!("{} in", action.coming()), clock(left));
    let (width, height) = (SIZE.0 * rem, SIZE.1 * rem);
    let x = tile.x + PAD * rem;
    let button = Rect::new(
        tile.end() - PAD * rem - width,
        tile.y + (tile.height - height) / 2.0,
        width,
        height,
    );
    let wide = button.x - x - 0.5 * rem;
    let over = Rect::new(x, tile.y + 0.6 * rem, wide, 1.3 * rem);
    let look = text(&words, SMALL * rem, Ink::Text);
    column.put(part("coming", over, look));
    let under = Rect::new(x, over.bottom(), wide, 2.1 * rem);
    column.put(Part {
        name: format!("{words} {time}"),
        role: Role::Text,
        ..part("left", under, bold(&time, BIG * rem, Ink::Text))
    });
    column.put(Part {
        name: "Cancel".into(),
        role: Role::Button,
        act: Some(Host::act(CANCEL)),
        ..part(
            "cancel",
            button,
            Look::Button {
                sign: None,
                label: "Cancel".into(),
                lit: None,
            },
        )
    });
}

fn failed(column: &mut Column, problem: &str) {
    let rem = column.rem;
    let tile = column.tile(2.6 * rem, NEAR);
    column.put(part("problem tile", tile, Look::Tile { lit: false }));
    let inside = Rect {
        x: tile.x + PAD * rem,
        width: tile.width - 2.0 * PAD * rem,
        ..tile
    };
    column.put(Part {
        name: problem.into(),
        role: Role::Text,
        ..part("problem", inside, text(problem, SMALL * rem, Ink::Alert))
    });
}

/// It stays where it is when it's clicked once, for the second click to be at the same place.
fn row(column: &mut Column, action: Action, armed: bool) {
    const ROW: f32 = 3.2;
    const AGAIN: &str = "Click again to confirm";
    let (rem, name) = (column.rem, action.name());
    let id = |part: &str| format!("{part} {name}");
    let tile = column.tile(ROW * rem, NEAR);
    column.put(part(&id("tile"), tile, Look::Tile { lit: armed }));
    let called = if armed {
        format!("{name}. {AGAIN}")
    } else {
        name.into()
    };
    let act = Host::act(name);
    let button = press(&id("use"), tile, tile, rem, called, Role::Button, act);
    column.put(button);
    let around = (tile.height - SIGN * rem) / 2.0;
    let sign = Rect::new(tile.x + around, tile.y + around, SIGN * rem, SIGN * rem);
    let look = Look::Round {
        sign: action.sign(),
        plate: if armed { Plate::Accent } else { Plate::Soft },
    };
    column.put(part(&id("sign"), sign, look));
    let x = sign.end() + 0.7 * rem;
    let whole = tile.end() - PAD * rem - x;
    let words = Rect::new(x, tile.y, 0.4 * whole, tile.height);
    column.put(part(&id("name"), words, bold(name, rem, Ink::Text)));
    if armed {
        let rest = Rect::new(words.end(), tile.y, 0.6 * whole, tile.height);
        let look = aligned(text(AGAIN, SMALL * rem, Ink::Text), false, 1.0);
        column.put(part(&id("again"), rest, look));
    }
}
