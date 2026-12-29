//! Newer versions: the sign on the bar, what the settings say, and changing to one.

use super::{App, Event};
use crate::{guard, power};
use quartz_core::update::{Release, Step, said};
use quartz_platform::update::{self, Lookout};
use serde_json::{Value, json};
use std::path::PathBuf;
use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE},
};

const NOW: &str = env!("CARGO_PKG_VERSION");

/// What it is unless GitHub built it.
const UNRELEASED: &str = "0.1.0";

#[derive(Default)]
pub struct Updates {
    lookout: Option<Lookout>,
    found: Option<Release>,
    step: Step,
}

impl App {
    /// Looks for newer ones, or doesn't any more. Gives whether that shows on the bar.
    pub(super) fn go_on_updates(&mut self) -> bool {
        let wanted = self.settings.updates.check;
        // One that was built here isn't changed for a released one, which can be older. A test, or a bar that only makes pictures, asks nobody but a stand-in.
        let may = (power::is_real() && NOW != UNRELEASED)
            || std::env::var_os("QUARTZ_UPDATE_PORT").is_some();
        if !wanted {
            self.updates.lookout = None;
            if self.updates.step != Step::Getting {
                self.updates.found = None;
            }
        } else if may && self.updates.lookout.is_none() {
            let (send, files) = ((self.send)(), self.files.clone());
            self.updates.lookout = Some(Lookout::start(
                NOW,
                self.files.last_failed_update(),
                move |release| send(Event::Release(release)),
                move |text| files.log(&text),
            ));
        }
        let shows = self.updates.found.is_some();
        std::mem::replace(&mut self.state.update, shows) != shows
    }

    pub(super) fn take_release(&mut self, release: Release) {
        if self.updates.step == Step::Getting || !self.settings.updates.check {
            return;
        }
        if self.updates.found.as_ref() != Some(&release) {
            self.files
                .log(&format!("updates: {} is out", release.version));
            self.updates.step = Step::Offered;
            self.updates.found = Some(release);
        }
        self.state.update = true;
    }

    pub(super) fn get_update(&mut self) {
        let Some(release) = &self.updates.found else {
            return;
        };
        if self.updates.step == Step::Getting {
            return;
        }
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(error) => return self.updates.step = Step::Failed(error.to_string()),
        };
        let send = (self.send)();
        update::get(release, guard::new(&exe), move |got| {
            send(Event::Update(got))
        });
        self.updates.step = Step::Getting;
    }

    pub(super) fn take_update(&mut self, got: Result<PathBuf, String>) {
        let Some(release) = &self.updates.found else {
            return;
        };
        let version = release.version.clone();
        let done = got.and_then(|_| guard::swap(&version).map_err(|error| error.to_string()));
        match done {
            Ok(()) => {
                self.files.log(&format!("changing to {version}"));
                unsafe { _ = PostMessageW(Some(self.window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            }
            Err(error) => {
                self.files.log(&format!("update: {error}"));
                self.updates.step = Step::Failed(error);
            }
        }
    }

    /// What the settings say about it. Nothing while there's none.
    pub(super) fn about_update(&self) -> Vec<(String, bool)> {
        let found = self.updates.found.as_ref();
        found.map_or(Vec::new(), |release| said(release, NOW, &self.updates.step))
    }

    pub(super) fn is_updating(&self) -> bool {
        self.updates.step == Step::Getting
    }

    pub(super) fn report_update(&self) -> Value {
        json!({
            "looking": self.updates.lookout.is_some(),
            "version": self.updates.found.as_ref().map(|release| &release.version),
            "said": self.about_update().into_iter().map(|(text, _)| text).collect::<Vec<_>>(),
        })
    }
}
