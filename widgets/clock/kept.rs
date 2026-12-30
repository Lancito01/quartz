//! `home.json`, with the timers, the events of one's own and the to-do list. Others may change it too: then both changes are
//! kept, and one that can't be read is kept beside the new one. What someone wrote there is never logged.

use super::home::{State, store};
use quartz_widget::json::{Map, Value};
use std::{
    io::{Error, ErrorKind, Read, Result},
    path::PathBuf,
};

#[derive(Default)]
pub struct Kept {
    /// Without one nothing is kept.
    path: Option<PathBuf>,
    /// The file as it was read or written last: its text, what that says, and what of it isn't known here.
    text: String,
    base: State,
    more: Map<String, Value>,
    /// Something in the file can't be read, so it's kept before it's replaced.
    wrong: bool,
    /// The state has to be written, which failed.
    pub behind: bool,
}

impl Kept {
    fn read(&self) -> Result<String> {
        let Some(path) = &self.path else {
            return Ok(String::new());
        };
        let file = match std::fs::File::open(path) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(String::new()),
            file => file?,
        };
        let mut bytes = Vec::new();
        file.take(store::LARGEST as u64 + 1).read_to_end(&mut bytes)?;
        // One that's too large isn't ours, and as wrong as any other.
        bytes.truncate(store::LARGEST);
        Ok(String::from_utf8(bytes).unwrap_or_else(|_| "?".into()))
    }

    /// With what's in the file at this time.
    pub fn start(path: Option<PathBuf>, now: i64, log: &dyn Fn(&str)) -> (Self, State) {
        let mut kept = Self { path, ..Self::default() };
        let text = kept.read().unwrap_or_else(|error| {
            log(&format!("home.json can't be read: {error}"));
            // Whatever it says has to be read before it's replaced.
            "?".into()
        });
        let read = store::read(&text);
        if !read.whole {
            log("home.json: something in it can't be read, so the file is kept when a new one is written");
        }
        (kept.wrong, kept.text, kept.more) = (!read.whole, text, read.more);
        kept.base = read.state.clone();
        let mut state = read.state;
        state.settle(now);
        (kept, state)
    }

    /// The file may have been changed by someone else. Whether the state is another now, which may have to be kept.
    pub fn look(&mut self, state: &mut State, now: i64, log: &dyn Fn(&str)) -> bool {
        let Ok(text) = self.read() else {
            return false;
        };
        if text == self.text || text.is_empty() {
            return false;
        }
        let read = store::read(&text);
        // It may be half written. If that's all there will be, it's kept once ours is written.
        if !read.whole {
            return false;
        }
        self.join(state, text, read, now, log);
        true
    }

    /// Whether what's in the file isn't all there is.
    pub fn differs(&self, state: &State) -> bool {
        *state != self.base
    }

    fn join(&mut self, state: &mut State, text: String, read: store::Read, now: i64, log: &dyn Fn(&str)) {
        *state = store::merged(&self.base, state, &read.state);
        state.settle(now);
        (self.base, self.more, self.text, self.wrong) = (read.state, read.more, text, false);
        log("home.json was changed by another program, and both changes are kept");
    }

    pub fn save(&mut self, state: &mut State, now: i64, log: &dyn Fn(&str)) {
        if let Err(error) = self.write(state, now, log) {
            if !self.behind {
                log(&format!("home.json can't be written: {error}"));
            }
            self.behind = true;
        }
    }

    fn write(&mut self, state: &mut State, now: i64, log: &dyn Fn(&str)) -> Result<()> {
        let Some(path) = self.path.clone() else {
            return Ok(());
        };
        let there = self.read()?;
        if there != self.text {
            let read = store::read(&there);
            if read.whole && !there.is_empty() {
                self.join(state, there, read, now, log);
            } else {
                self.wrong = !read.whole;
            }
        }
        if self.wrong {
            let kept = |number: u32| path.with_file_name(format!("home.json.wrong-{number}"));
            let free = (1..1000).map(kept).find(|path| !path.exists());
            let free = free.ok_or_else(|| Error::other("too many wrong ones are kept"))?;
            std::fs::copy(&path, &free)?;
            let name = free.file_name().unwrap_or_default().to_string_lossy();
            log(&format!("home.json couldn't be read, and is kept as {name}"));
            self.wrong = false;
        }
        let text = store::write(state, &self.more);
        // Two programs don't write the same one.
        let new = path.with_file_name(format!("home.json.new-{}", std::process::id()));
        let written = std::fs::write(&new, &text).and_then(|()| std::fs::rename(&new, &path));
        if written.is_err() {
            _ = std::fs::remove_file(&new);
        }
        written?;
        (self.text, self.base, self.behind) = (text, state.clone(), false);
        Ok(())
    }
}
