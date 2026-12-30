//! Who uses the microphone or a camera, for the signs beside the time and the panel. Only looked at while the bar is there to
//! show it.

use quartz_widget::{
    Host,
    json::{self, Value},
    private::{
        capture::{Capture, User, joined},
        network::Watch,
    },
};
use std::time::Duration;

/// How often what stands in for it in a test is looked at.
const STAND_IN_EVERY: Duration = Duration::from_millis(100);

enum Source {
    Real { _source: Capture },
    Pretend { _source: Watch },
    /// A test without a file, where whoever uses the PC doesn't matter.
    Nobody,
}

#[derive(Default)]
pub struct Used {
    source: Option<Source>,
    pub users: Vec<User>,
}

/// Who does now.
pub struct Users(pub Vec<User>);

/// For tests: who does, from the file `QUARTZ_CAPTURE` names, which can be changed.
fn stand_in(file: &str) -> Vec<User> {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let given: Vec<Value> = json::from_str(&text).unwrap_or_default();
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

impl Used {
    /// `on` is whether anyone wants to know, and `seen` whether it shows.
    pub fn look(&mut self, on: bool, seen: bool, host: &Host) {
        if !on || !seen {
            // What's known is kept for when the bar is back, unless nobody wants to know any more.
            self.source = None;
            if !on {
                self.users.clear();
            }
        } else if self.source.is_none() {
            self.source = Some(match std::env::var("QUARTZ_CAPTURE") {
                Ok(file) => {
                    let mut last = None;
                    let read = move || {
                        let users = stand_in(&file);
                        let other = last.as_ref() != Some(&users);
                        last = Some(users.clone());
                        other.then_some(users)
                    };
                    let host = host.clone();
                    let send = move |users: Option<Vec<User>>| users.into_iter().for_each(|users| host.post(Users(users)));
                    Source::Pretend { _source: Watch::start(STAND_IN_EVERY, read, send) }
                }
                Err(_) if host.is_real() => {
                    let (told, log) = (host.clone(), host.clone());
                    Source::Real {
                        _source: Capture::start(move |users| told.post(Users(users)), move |text| log.log(&text)),
                    }
                }
                Err(_) => Source::Nobody,
            });
        }
    }

    pub fn take(&mut self, users: Vec<User>) {
        // One that was on its way when nothing showed it any more.
        if self.source.is_some() {
            self.users = users;
        }
    }
}
