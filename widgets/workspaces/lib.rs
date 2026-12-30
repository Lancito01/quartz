//! The workspaces of each monitor on its bar, with what's beside them: a map of the windows, signs, the modes that are on and
//! the icons of the open windows. Quartz has the line to GlazeWM, the icons, and the layouts behind the map.

use quartz_widget::{
    Done, Face, Host, Input, Symbol, Tabs, Widget,
    json::{Value, json},
    private::desk::{Bar, Desk, Mode, Workspace},
    tabs::{Note, Says, Style, Tab, Window},
};
use std::{borrow::Cow, sync::Arc};

/// As in `widget.json`.
struct Options {
    names: bool,
    style: Style,
    /// `None` for when it's tight.
    thin: Option<bool>,
    scroll: bool,
    dim: bool,
    icons: bool,
    click: bool,
    map: bool,
    paused: bool,
}

pub struct Workspaces {
    host: Host,
    options: Options,
    desk: Arc<Desk>,
}

pub fn make(host: Host) -> Workspaces {
    Workspaces { host, options: read(&Value::Null), desk: Arc::default() }
}

fn read(options: &Value) -> Options {
    let on = |key: &str| options[key] != false;
    Options {
        names: on("showNames"),
        style: match options["style"].as_str() {
            Some("keys") => Style::Keys,
            Some("track") => Style::Track,
            Some("solid") => Style::Solid,
            _ => Style::String,
        },
        thin: options["thinButtons"].as_bool(),
        scroll: on("scrollToSwitch"),
        dim: on("dimEmpty"),
        icons: on("showIcons"),
        click: on("clickToFocus"),
        map: on("showLayout"),
        paused: on("showPaused"),
    }
}

/// Which colour one has. The number in its name decides where there is one, so that it stays the same when others come and go.
pub fn color(name: &str, position: usize) -> &'static str {
    const ALL: [&str; 5] = ["ws-1", "ws-2", "ws-3", "ws-4", "ws-5"];
    let number = name.trim_start_matches(|c: char| !c.is_ascii_digit());
    let digits = number.len() - number.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    match number[..digits].parse::<usize>() {
        Ok(number) => ALL[(number % 5 + 4) % 5],
        Err(_) => ALL[position % 5],
    }
}

fn sign(key: &str, symbol: Symbol, color: &'static str, stays: bool) -> Note {
    Note { key: key.into(), says: Says::Sign(symbol, Cow::Borrowed(color)), stays }
}

fn mode_key(mode: &Mode) -> String {
    format!("mode {}", mode.name)
}

impl Workspaces {
    fn tab(&self, position: usize, space: &Workspace) -> Tab {
        Tab {
            key: space.id.clone(),
            label: space.label().to_owned(),
            color: Cow::Borrowed(color(&space.name, position)),
            current: space.is_displayed,
            dim: self.options.dim && space.windows.is_empty() && !space.is_displayed,
        }
    }

    fn spaces(&self) -> impl Iterator<Item = &Workspace> {
        self.desk.monitors.iter().flat_map(|monitor| &monitor.workspaces)
    }

    fn send(&self, command: Option<String>) {
        if let Some(command) = command {
            self.host.manage(command);
        }
    }

    /// Goes through those of a monitor, and stops at either end.
    fn turn(&self, on: &str, steps: i32) {
        let Some((_, monitor)) = self.desk.on(on) else {
            return;
        };
        let all = &monitor.workspaces;
        let Some(current) = all.iter().position(|space| space.is_displayed) else {
            return;
        };
        let next = (current as i32).saturating_sub(steps).clamp(0, all.len() as i32 - 1) as usize;
        if next != current {
            self.send(all[next].focus_command());
        }
    }
}

impl Widget for Workspaces {
    fn options(&mut self, options: &Value) {
        self.options = read(options);
    }

    fn wanted(&mut self, _on_bar: bool, _open: bool) {}

    fn desk(&mut self, desk: &Arc<Desk>) {
        self.desk = desk.clone();
    }

    /// It's another one on each monitor.
    fn face(&self) -> Option<Face> {
        None
    }

    fn face_on(&self, bar: &Bar) -> Option<Face> {
        let options = &self.options;
        let mut face = Tabs { style: options.style, ..Tabs::default() };
        // Nothing else says so while it's on, so it's never without room.
        if bar.through {
            face.notes.push(sign("through", Symbol::NoPointer, "click-through", true));
        }
        // As narrow as can be then, to leave more of what's under the bar.
        face.thin = if bar.through { Some(true) } else { options.thin };
        let all = self.desk.on(bar.monitor).map_or(&[][..], |(_, monitor)| &monitor.workspaces);
        if options.names {
            face.tabs = all.iter().enumerate().map(|(position, space)| self.tab(position, space)).collect();
        }
        if !all.is_empty() {
            if self.desk.paused && options.paused {
                face.notes.push(sign("paused", Symbol::Pause, "paused", false));
            }
            face.notes.extend(self.desk.modes.iter().map(|mode| Note {
                key: mode_key(mode),
                says: Says::Words(mode.label().to_owned()),
                stays: false,
            }));
        }
        if let Some(shown) = all.iter().find(|space| space.is_displayed) {
            face.map = options.map.then(|| (bar.map)(shown));
            if options.icons {
                let one = |window: &quartz_widget::private::desk::Window| Window {
                    key: window.id.clone(),
                    handle: window.handle,
                    focused: window.has_focus,
                };
                face.windows = shown.windows.iter().map(one).collect();
            }
        }
        let nothing = face.tabs.is_empty() && face.map.is_none() && face.notes.is_empty() && face.windows.is_empty();
        (!nothing).then(|| Face::Tabs(Box::new(face)))
    }

    /// Without GlazeWM only the sign that clicks go through can be left.
    fn is_partial(&self) -> bool {
        !self.desk.connected
    }

    fn idle(&self) -> &'static str {
        if !self.desk.connected {
            "GlazeWM can't be reached"
        } else if !self.options.names {
            "its numbers and names are off, and nothing else of it has something to show"
        } else {
            "GlazeWM has none on this monitor"
        }
    }

    fn wheels(&self) -> bool {
        self.options.scroll
    }

    fn input(&mut self, input: Input) -> Done {
        match input {
            Input::Tab(key) => {
                let mode = self.desk.modes.iter().find(|mode| mode_key(mode) == key);
                let space = self.spaces().find(|space| space.id == key);
                let leave = mode.and_then(|mode| mode.leave_command());
                self.send(leave.or_else(|| space?.focus_command()));
            }
            Input::Window(key) if self.options.click => {
                let mut windows = self.spaces().flat_map(|space| &space.windows);
                let window = windows.find(|window| window.id == key);
                self.send(window.and_then(|window| window.focus_command()));
            }
            Input::Turn { on, steps } => self.turn(on, steps),
            _ => {}
        }
        Done::Nothing
    }

    fn status(&self) -> Value {
        json!({ "style": self.options.style })
    }
}
