//! The power button and its flyout, and what's coming because of what's clicked there. The wait is ours and not Windows',
//! which would force programs shut at its end, so it's over when Quartz ends.

pub mod state;

use quartz_widget::{
    Face, Host, Input, News, Widget,
    flyout::Sheet,
    json::{Value, json},
    private::power::{self, Do, Outcome},
};
use state::{Action, CANCEL, Power};
use std::{thread, time::Duration};

pub struct Button {
    host: Host,
    delay: f64,
    power: Power,
    /// How much of the wait is left, while there's one.
    ring: Option<u8>,
    open: bool,
    /// Of the threads that wait, only the last one counts.
    ticks: u32,
}

enum Told {
    Tick(u32),
    Came(Action, Outcome),
}

pub fn make(host: Host) -> Button {
    Button { host, delay: 60.0, power: Power::default(), ring: None, open: false, ticks: 0 }
}

impl Button {
    fn choose(&mut self, action: Action) {
        let done = self.power.choose(action, power::now(), self.delay);
        self.follow(done);
    }

    fn cancel(&mut self) {
        if let Some(says) = self.power.says() {
            self.host.log(&format!("power: {says} was cancelled"));
        }
        self.power.cancel();
        self.follow(None);
    }

    /// Time went by, or the PC `woke`.
    fn go_on(&mut self, woke: bool) {
        let coming = self.power.says();
        let done = self.power.go_on(power::now(), woke);
        if done.is_none() && coming.is_some() && self.power.says().is_none() {
            self.say_problem();
        }
        self.follow(done);
    }

    fn follow(&mut self, done: Option<Action>) {
        if let Some(action) = done {
            self.perform(action);
        }
        let now = power::now();
        let coming = self.power.coming(now);
        if let (Some((action, left, _)), None) = (coming, self.ring) {
            self.host.log(&format!("power: {} in {left} s", action.name()));
        }
        self.ring = coming.map(|(_, _, part)| (100.0 * part).ceil() as u8);
        self.ticks = self.ticks.wrapping_add(1);
        if let Some(wait) = self.power.wait(now) {
            // A moment more, as it would be too early otherwise.
            let wait = Duration::from_millis((wait * 1000.0) as u64 + 10);
            let (host, tick) = (self.host.clone(), self.ticks);
            thread::spawn(move || {
                thread::sleep(wait);
                host.post(Told::Tick(tick));
            });
        }
    }

    fn perform(&mut self, action: Action) {
        let ask = match action {
            Action::Quit => return self.host.quit(),
            Action::Lock => Do::Lock,
            Action::Sleep => Do::Sleep,
            Action::SignOut => Do::SignOut,
            Action::Restart => Do::Restart,
            Action::ShutDown => Do::ShutDown,
        };
        self.host.close_flyout();
        if self.host.pretend(&format!("power {}", action.name())) {
            return;
        }
        // Nothing of the owner's PC in a copy that could be a test.
        if !self.host.is_real() {
            return self.came(action, Outcome::Refused);
        }
        // It can take as long as the PC sleeps.
        let host = self.host.clone();
        let run = move || host.post(Told::Came(action, power::run(ask)));
        if let Err(error) = thread::Builder::new().name("power".into()).spawn(run) {
            self.came(action, Outcome::Failed(error.to_string()));
        }
    }

    fn came(&mut self, action: Action, outcome: Outcome) {
        let name = action.name();
        match outcome {
            Outcome::Done => self.host.log(&format!("power: {name}")),
            Outcome::Refused => self.host.log(&format!("power: {name} was left out, as this may be a test")),
            Outcome::Failed(why) => {
                let name = name.to_lowercase();
                self.power.problem = Some(format!("Couldn't {name}: {}", why.trim()));
                self.say_problem();
            }
        }
    }

    /// Quartz puts it beside the bar, if it isn't on the flyout already.
    fn say_problem(&mut self) {
        if let Some(problem) = &self.power.problem {
            self.host.log(&format!("power: {problem}"));
            self.host.say(problem);
        }
    }
}

impl Widget for Button {
    fn options(&mut self, options: &Value) {
        self.delay = options["delay"].as_f64().unwrap_or(60.0).round();
    }

    fn wanted(&mut self, _on_bar: bool, open: bool) {
        // The flyout is gone, and with it what was clicked once and what was said.
        if self.open && !open {
            self.power.disarm();
            self.power.problem = None;
        }
        self.open = open;
    }

    fn told(&mut self, news: News) {
        match news.downcast::<Told>().map(|told| *told) {
            Ok(Told::Tick(tick)) if tick == self.ticks => self.go_on(false),
            Ok(Told::Came(action, outcome)) => self.came(action, outcome),
            _ => {}
        }
    }

    fn face(&self) -> Option<Face> {
        Some(Face::Button { ring: self.ring })
    }

    fn sheet(&self, rem: f32) -> Sheet {
        self.power.sheet(power::now(), rem)
    }

    fn input(&mut self, input: Input) -> quartz_widget::Done {
        match input {
            Input::Act { does: CANCEL, middle: false } => self.cancel(),
            Input::Act { does, middle: false } => {
                if let Some(action) = Action::ALL.into_iter().find(|one| one.name() == does) {
                    self.choose(action);
                }
            }
            Input::Woke => self.go_on(true),
            _ => {}
        }
        quartz_widget::Done::Nothing
    }

    fn status(&self) -> Value {
        let coming = self.power.coming(power::now());
        json!({
            "armed": self.power.armed().map(Action::name),
            "coming": coming.map(|(action, ..)| action.name()),
            "left": coming.map(|(_, left, _)| left),
            "ring": self.ring,
            "problem": self.power.problem,
        })
    }
}
