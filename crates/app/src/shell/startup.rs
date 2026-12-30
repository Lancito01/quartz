//! Whether Quartz starts with Windows, which Windows keeps and not the settings file. Only the owner's own copy reads or
//! changes it.

use super::App;
use crate::panel::Hint;
use quartz_core::{form::STARTUP, startup::Startup};
use quartz_platform::{startup, takeover};

#[derive(Default)]
pub struct Known {
    pub state: Startup,
    trouble: Option<String>,
}

impl App {
    /// Looks it up when the settings open. For tests, `QUARTZ_STARTUP` says it.
    pub(super) fn look_at_startup(&mut self) {
        self.startup.trouble = None;
        self.startup.state = match takeover::ask(cfg!(test)) {
            Some(yes) => startup::read(yes),
            None => match std::env::var("QUARTZ_STARTUP").as_deref() {
                Ok("on") => Startup::On,
                Ok("forbidden") => Startup::Forbidden,
                Ok("off") | Err(_) => Startup::Off,
                Ok(path) => Startup::Elsewhere(path.into()),
            },
        };
    }

    pub(super) fn set_startup(&mut self, on: bool) {
        if self.pretend(&format!("startup {on}")) {
            self.startup.state = if on { Startup::On } else { Startup::Off };
            return;
        }
        let Some(yes) = takeover::ask(cfg!(test)) else {
            return;
        };
        let done = startup::turn(yes, on);
        self.startup.state = startup::read(yes);
        self.files.log(match (&done, on) {
            (Ok(()), true) => "Quartz starts with Windows from now on",
            (Ok(()), false) => "Quartz doesn't start with Windows any more",
            (Err(_), _) => "starting with Windows couldn't be changed",
        });
        self.startup.trouble = done
            .err()
            .map(|error| format!("Windows refused: {}", error.message()));
    }

    pub(super) fn startup_hint(&self) -> Option<Hint> {
        let trouble = self.startup.trouble.clone().map(|text| (text, false));
        let (text, off) = trouble.or_else(|| self.startup.state.about())?;
        Some(Hint {
            path: STARTUP,
            text,
            off,
        })
    }
}
