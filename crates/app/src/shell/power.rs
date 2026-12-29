//! What's clicked on the power flyout, and what's coming because of it. The wait is ours and not Windows', which would force
//! programs shut at its end, so it's over when this program ends.

use super::{App, Event, SAID, SAID_FOR, TIP};
use crate::power::{self, Outcome};
use quartz_core::{flyout::Kind, form, power::Action, settings::Item};
use serde_json::{Value, json};
use windows::Win32::{
    System::SystemInformation::GetTickCount64,
    UI::WindowsAndMessaging::{KillTimer, SetTimer},
};
use windows_core::Result;

/// What was clicked once is forgotten, or what's coming is a second closer. Only there while there's either.
pub const COMING: usize = 16;

/// In seconds. It also counts while the PC sleeps, and has nothing to do with the time of day.
fn now() -> f64 {
    unsafe { GetTickCount64() as f64 / 1000.0 }
}

impl App {
    pub(super) fn choose_power(&mut self, action: Action) {
        let delay = f64::from(self.settings.power.delay).round();
        let done = self.power.choose(action, now(), delay);
        self.follow_power(done);
    }

    pub(super) fn cancel_power(&mut self) {
        if let Some(says) = self.power.says() {
            self.files.log(&format!("power: {says} was cancelled"));
        }
        self.power.cancel();
        self.follow_power(None);
    }

    /// Time went by, or the PC `woke`.
    pub(super) fn go_on_power(&mut self, woke: bool) {
        let (now, coming) = (now(), self.power.says());
        let done = self.power.go_on(now, woke);
        if done.is_none() && coming.is_some() && self.power.says().is_none() {
            self.say_problem();
        }
        self.follow_power(done);
    }

    fn follow_power(&mut self, done: Option<Action>) {
        if let Some(action) = done {
            self.do_power(action);
        }
        let now = now();
        let coming = self.power.coming(now);
        if let (Some((action, left, _)), None) = (coming, self.state.coming) {
            let name = action.name();
            self.files.log(&format!("power: {name} in {left} s"));
        }
        self.state.coming = coming.map(|(_, _, part)| (100.0 * part).ceil() as u8);
        unsafe {
            match self.power.wait(now) {
                // A moment more, as it would be too early otherwise.
                Some(wait) => {
                    let wait = (wait * 1000.0) as u32 + 10;
                    _ = SetTimer(Some(self.window), COMING, wait, None);
                }
                None => _ = KillTimer(Some(self.window), COMING),
            }
        }
    }

    fn do_power(&mut self, action: Action) {
        if action == Action::Quit {
            return self.act(form::Action::Quit);
        }
        self.try_flyout(|app| app.close_flyout(true));
        if self.pretend(&format!("power {}", action.name())) {
            return;
        }
        // It can take as long as the PC sleeps.
        let send = (self.send)();
        let run = move || send(Event::Power(action, power::run(action)));
        let started = std::thread::Builder::new().name("power".into()).spawn(run);
        if let Err(error) = started {
            self.power_done(action, Outcome::Failed(error.to_string()));
        }
    }

    pub(super) fn power_done(&mut self, action: Action, outcome: Outcome) {
        let name = action.name();
        match outcome {
            Outcome::Done => self.files.log(&format!("power: {name}")),
            Outcome::Refused => {
                let text = format!("power: {name} was left out, as this may be a test");
                self.files.log(&text);
            }
            Outcome::Failed(why) => {
                let name = name.to_lowercase();
                self.power.problem = Some(format!("Couldn't {name}: {}", why.trim()));
                self.say_problem();
            }
        }
    }

    /// Beside the bar, if it isn't on the flyout already.
    fn say_problem(&mut self) {
        let Some(problem) = self.power.problem.clone() else {
            return;
        };
        self.files.log(&format!("power: {problem}"));
        let shown = self.open_flyout().map(|open| open.kind) == Some(Kind::Power);
        if !shown && !self.hidden {
            if let Some(at) = self.near_pointer() {
                self.try_flyout(|app| app.say(Item::Power, at, problem));
            }
        }
    }

    /// Something about this section, beside the bar with this number.
    pub(super) fn say(&mut self, about: Item, at: usize, text: String) -> Result<()> {
        crate::access::say(self.window, &text);
        let Some(strip) = self.strips.get(at) else {
            return Ok(());
        };
        let places = strip.bar.places();
        let at = places.item(about).and_then(|placed| {
            let island = places.islands[placed.island]?;
            Some(island.x + placed.span.x + placed.span.width / 2.0)
        });
        let first = || places.islands.iter().flatten().next();
        let at = at.or_else(|| first().map(|island| island.x + island.width / 2.0));
        let tip = strip.bar.tip(TIP, text, at.unwrap_or_default())?;
        self.tip = Some((strip.screen.name.clone(), tip));
        self.announcing = true;
        unsafe { SetTimer(Some(self.window), SAID, SAID_FOR, None) };
        Ok(())
    }

    pub(super) fn power_sheet(&self) -> quartz_core::flyout::Sheet {
        self.power.sheet(now(), self.settings.theme.font_size)
    }

    /// The flyout is gone, and with it what was clicked once and what was said.
    pub(super) fn leave_power(&mut self) {
        self.power.disarm();
        self.power.problem = None;
    }

    pub(super) fn report_power(&self) -> Value {
        let coming = self.power.coming(now());
        json!({
            "armed": self.power.armed().map(Action::name),
            "coming": coming.map(|(action, ..)| action.name()),
            "left": coming.map(|(_, left, _)| left),
            "ring": self.state.coming,
            "problem": self.power.problem,
        })
    }
}
