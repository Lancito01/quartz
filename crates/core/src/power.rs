//! Locking, sleeping, signing out, restarting and shutting down: each takes a second click, and the last two a wait that can
//! be cancelled. Times are seconds of a clock that also goes on while the PC sleeps, and that nobody can set.

use crate::{
    flyout::{Act, Ink, Look, Part, Plate, Role, Sheet, Sign},
    lay::{BIG, Column, NEAR, PAD, SMALL, aligned, bold, part, press, text},
    panel::Rect,
};

/// How long the second click is waited for.
pub const CONFIRM: f64 = 3.0;
/// One that comes sooner than this is the rest of a double click, and counts as a first one.
pub const SOONEST: f64 = 0.5;
/// This long after its time it isn't done any more: the PC slept, or was too busy.
const LATE: f64 = 3.0;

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
    const CANCEL: (f32, f32) = (6.0, 2.2);
    let rem = column.rem;
    let tile = column.tile(HEIGHT * rem, NEAR);
    column.put(part("coming tile", tile, Look::Tile { lit: true }));
    let (words, time) = (format!("{} in", action.coming()), clock(left));
    let (width, height) = (CANCEL.0 * rem, CANCEL.1 * rem);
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
        act: Some(Act::Stay),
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
    let act = Act::Power(action);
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

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;

    /// Clicked once at 0 and again a second later.
    fn confirmed(action: Action, delay: f64) -> (Power, Option<Action>) {
        let mut power = Power::default();
        assert_eq!(power.choose(action, 0.0, delay), None);
        let done = power.choose(action, 1.0, delay);
        (power, done)
    }

    #[test]
    fn each_takes_a_second_click() {
        for action in Action::ALL {
            let (mut power, done) = confirmed(action, 0.0);
            assert_eq!(done, Some(action));
            // It's over then, and the next click is a first one.
            assert_eq!((power.armed(), power.wait(1.0)), (None, None));
            assert_eq!(power.choose(action, 2.0, 0.0), None);
        }
        // Not one of something else, or too late.
        let mut power = Power::default();
        assert_eq!(power.choose(Lock, 0.0, 0.0), None);
        assert_eq!(power.choose(Sleep, 1.0, 0.0), None);
        assert_eq!(power.choose(Lock, 2.0, 0.0), None);
        assert_eq!(power.choose(Lock, 2.0 + CONFIRM, 0.0), None);
        assert_eq!(power.armed(), Some(Lock));
        assert_eq!(power.wait(6.0), Some(2.0));
        assert_eq!(power.go_on(7.9, false), None);
        assert_eq!(power.armed(), Some(Lock));
        assert_eq!(power.go_on(8.0, false), None);
        assert_eq!((power.armed(), power.wait(8.0)), (None, None));
        // Nor one from before the flyout closed.
        power.choose(Lock, 9.0, 0.0);
        power.disarm();
        assert_eq!(power.choose(Lock, 10.0, 0.0), None);
    }

    #[test]
    fn a_double_click_or_any_number_of_them_does_not_confirm() {
        let mut power = Power::default();
        for click in 0..20 {
            assert_eq!(power.choose(Lock, f64::from(click) * 0.3, 0.0), None);
        }
        // After a pause it does.
        assert_eq!(power.choose(Lock, 5.7 + SOONEST, 0.0), Some(Lock));
    }

    #[test]
    fn only_restarting_and_shutting_down_wait() {
        for action in [Lock, Sleep, SignOut, Quit] {
            assert_eq!(confirmed(action, 60.0).1, Some(action));
        }
        for action in [Restart, ShutDown] {
            let (mut power, done) = confirmed(action, 60.0);
            assert_eq!(done, None);
            assert_eq!(power.coming(1.0), Some((action, 60, 1.0)));
            assert_eq!(power.go_on(60.9, false), None);
            assert_eq!(power.coming(60.9).map(|(_, left, _)| left), Some(1));
            assert_eq!(power.go_on(61.0, false), Some(action));
            // Only once.
            assert_eq!(power.go_on(61.0, false), None);
            assert_eq!((power.coming(61.0), power.wait(61.0)), (None, None));
        }
    }

    #[test]
    fn it_wakes_up_once_a_second_and_only_while_something_is_coming() {
        assert_eq!(Power::default().wait(5.0), None);
        let (power, _) = confirmed(ShutDown, 2.5);
        // Two and a half are shown as 3, then 2 and 1.
        let mut now = 1.0;
        let mut shown = Vec::new();
        while let Some((_, left, _)) = power.coming(now).filter(|(_, left, _)| *left > 0) {
            shown.push((left, power.wait(now).unwrap()));
            now += power.wait(now).unwrap();
        }
        assert_eq!(shown, [(3, 0.5), (2, 1.0), (1, 1.0)]);
        assert_eq!(now, 3.5);
        assert_eq!(power.wait(9.0), Some(0.0));
    }

    #[test]
    fn it_is_never_done_late() {
        let pending = || confirmed(Restart, 60.0).0;
        assert_eq!(pending().go_on(61.0 + LATE, false), Some(Restart));
        // The PC slept through it, whether that's heard of first or not.
        for (now, woke) in [(61.1 + LATE, false), (9000.0, true), (61.5, true)] {
            let mut power = pending();
            assert_eq!(power.go_on(now, woke), None);
            assert_eq!(power.coming(now), None);
            assert!(power.problem.as_ref().unwrap().contains("restart"));
            assert_eq!(power.go_on(now, false), None);
            // It's said until something else is clicked.
            power.choose(Lock, now, 0.0);
            assert_eq!(power.problem, None);
        }
        // One that woke in time goes on.
        let mut power = pending();
        assert_eq!(power.go_on(30.0, true), None);
        assert_eq!(power.go_on(61.0, false), Some(Restart));
    }

    #[test]
    fn what_is_coming_can_be_cancelled_or_changed() {
        let (mut power, _) = confirmed(ShutDown, 60.0);
        // Another one that's only clicked once, or done meanwhile, leaves it alone.
        power.choose(Lock, 5.0, 60.0);
        assert_eq!(power.choose(Lock, 6.0, 60.0), Some(Lock));
        power.choose(Restart, 7.0, 10.0);
        assert_eq!(power.says(), Some("Shutting down"));
        assert_eq!(power.choose(Restart, 8.0, 10.0), None);
        assert_eq!(power.coming(8.0), Some((Restart, 10, 1.0)));
        // The flyout closing doesn't matter to it.
        power.disarm();
        assert_eq!(power.says(), Some("Restarting"));
        power.cancel();
        assert_eq!((power.go_on(18.0, false), power.wait(18.0)), (None, None));
    }

    #[test]
    fn the_flyout_says_what_a_click_does() {
        let find = |sheet: &Sheet, id: &str| sheet.find(id).cloned();
        let mut power = Power::default();
        let usual = power.sheet(0.0, 14.0);
        let acts = |sheet: &Sheet| {
            let acts = sheet.parts.iter().filter_map(|part| part.act.clone());
            acts.collect::<Vec<_>>()
        };
        assert_eq!(acts(&usual), Action::ALL.map(Act::Power));
        // Nothing moves on the first click.
        power.choose(ShutDown, 0.0, 60.0);
        let armed = power.sheet(0.0, 14.0);
        assert_eq!(armed.height, usual.height);
        let button = |sheet: &Sheet| find(sheet, "use Shut down").unwrap();
        assert_eq!(button(&armed).rect, button(&usual).rect);
        assert_eq!(button(&armed).name, "Shut down. Click again to confirm");
        assert_eq!(button(&usual).name, "Shut down");
        assert_eq!(find(&armed, "again Lock"), None);
        // The way out comes first, and the time goes on in place.
        power.choose(ShutDown, 1.0, 3605.0);
        let coming = power.sheet(1.0, 14.0);
        assert_eq!(acts(&coming)[0], Act::Stay);
        let left = |now| find(&power.sheet(now, 14.0), "left").unwrap();
        assert_eq!(left(1.0).name, "Shutting down in 1:00:05");
        assert_eq!(left(3600.0).name, "Shutting down in 0:06");
        assert!(left(1.0).is_like(&left(3600.0)));
        assert!(coming.height > usual.height);
        for sheet in [&usual, &armed, &coming] {
            let inside = |part: &Part| {
                part.rect.x >= 0.0
                    && part.rect.end() <= sheet.width
                    && part.rect.bottom() <= sheet.height
            };
            assert!(sheet.parts.iter().all(inside));
            let mut ids: Vec<_> = sheet.parts.iter().map(|part| &part.id).collect();
            ids.sort();
            ids.dedup();
            assert_eq!(ids.len(), sheet.parts.len());
        }
    }
}
