//! Who uses the microphone or a camera, for the sign beside the clock and the clock's panel. Only looked at while one of them
//! is there to show it.

use super::{App, Event, system::STAND_IN_EVERY};
use crate::power::is_real;
use quartz_core::{
    capture::{User, joined, seen, turned},
    settings::Item,
};
use quartz_platform::{capture::Capture, network::Watch};
use serde_json::Value;

enum Source {
    Real {
        _source: Capture,
    },
    Pretend {
        _source: Watch,
    },
    /// A test without a file, where whoever uses the PC doesn't matter.
    Nobody,
}

#[derive(Default)]
pub struct Used {
    source: Option<Source>,
    users: Vec<User>,
}

/// For tests: who does, from the file `QUARTZ_CAPTURE` names, which can be changed.
fn stand_in(file: &str) -> Vec<User> {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let given: Vec<Value> = serde_json::from_str(&text).unwrap_or_default();
    joined(given.iter().map(|given| {
        let name = given["name"].as_str().unwrap_or_default();
        User {
            file: name.to_lowercase(),
            name: name.into(),
            microphone: given["microphone"] == true,
            camera: given["camera"] == true,
        }
    }))
}

impl App {
    pub(super) fn look_at_capture(&mut self) {
        let wanted = self.settings.home.capture && self.on_a_bar(Item::Clock);
        if !wanted {
            // What's known is kept for when the bar is back, unless nobody wants to know any more.
            self.capture.source = None;
            if !self.settings.home.capture {
                self.capture.users.clear();
            }
        } else if self.capture.source.is_none() {
            let (send, log) = ((self.send)(), self.files.clone());
            self.capture.source = Some(match std::env::var("QUARTZ_CAPTURE") {
                Ok(file) => {
                    let mut last = None;
                    let read = move || {
                        let users = stand_in(&file);
                        let other = last.as_ref() != Some(&users);
                        last = Some(users.clone());
                        other.then_some(users)
                    };
                    let send = move |users: Option<Vec<User>>| {
                        users
                            .into_iter()
                            .for_each(|users| send(Event::Capture(users)));
                    };
                    Source::Pretend {
                        _source: Watch::start(STAND_IN_EVERY, read, send),
                    }
                }
                Err(_) if is_real() => Source::Real {
                    _source: Capture::start(
                        move |users| send(Event::Capture(users)),
                        move |text| log.log(&text),
                    ),
                },
                Err(_) => Source::Nobody,
            });
        }
    }

    pub(super) fn take_capture(&mut self, users: Vec<User>) {
        // One that was on its way when nothing showed it any more.
        if self.capture.source.is_some() {
            self.capture.users = users;
        }
    }

    pub(super) fn capture_users(&self) -> &[User] {
        &self.capture.users
    }

    /// Puts on the bar whether anyone does whom it's said of. Gives whether that's different.
    pub(super) fn say_capture(&mut self) -> bool {
        let home = &self.settings.home;
        let next = match home.capture {
            true => seen(&self.capture.users, &home.capture_quiet),
            false => [false; 2],
        };
        std::mem::replace(&mut self.state.capture, next) != next
    }

    /// Has the bar say it of this program, or not any more.
    pub(super) fn quiet_capture(&mut self, file: &str) {
        let user = self.capture.users.iter().find(|user| user.file == file);
        if let Some(user) = user {
            let quiet = turned(user, &self.settings.home.capture_quiet);
            self.set("home.captureQuiet", quiet.into());
        }
    }
}
