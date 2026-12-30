//! How loud it is, and the devices sound comes out of and goes into.

pub mod sheet;
mod stand_in;

use quartz_widget::{
    Done, Face, Host, Input, News, Symbol, Widget,
    flyout::{Ink, Sheet},
    json::{Value, json},
    private::sound::{Device, Devices, Level, Volume as Speaker},
};
use sheet::Sound;
use std::{
    thread,
    time::{Duration, Instant},
};

pub struct Volume {
    host: Host,
    /// What one notch of the wheel does, in percent.
    step: f32,
    wave: bool,
    level: Option<Level>,
    /// Hears of the volume from when it's first wanted: it can't be stopped.
    speaker: Option<Speaker>,
    /// Looks at the devices while the flyout is there or about to be.
    devices: Option<Devices>,
    sound: Sound,
    began: Instant,
    /// Whether a thread is waiting for what was set to be let go of.
    holding: bool,
}

/// What Windows says of the volume.
pub struct Heard(pub Option<Level>);
/// And of the devices.
struct Listed(Vec<Device>);
/// What was set has been held long enough.
struct Expired;

pub fn make(host: Host) -> Volume {
    Volume {
        host,
        step: 5.0,
        wave: false,
        level: None,
        speaker: None,
        devices: None,
        sound: Sound::default(),
        began: Instant::now(),
        holding: false,
    }
}

impl Volume {
    fn now(&self) -> f64 {
        self.began.elapsed().as_secs_f64()
    }

    fn speaker(&mut self) -> &Speaker {
        let host = &self.host;
        self.speaker.get_or_insert_with(|| {
            let (heard, log) = (host.clone(), host.clone());
            Speaker::start(move |level| heard.post(Heard(level)), move |text| log.log(&text))
        })
    }

    fn mute(&mut self) {
        if !self.host.pretend("keys.mute") {
            self.speaker().toggle_mute();
        } else if let Some(level) = &mut self.level {
            level.muted = !level.muted;
        }
    }

    fn turn(&mut self, notches: f32, what: &str) {
        if !self.host.pretend(what) {
            let by = notches * self.step;
            self.speaker().step(by);
        }
    }

    fn open(&mut self) {
        if let Some(devices) = stand_in::devices() {
            let now = self.now();
            self.sound.take(devices, now);
        } else {
            let (listed, log) = (self.host.clone(), self.host.clone());
            self.devices = Some(Devices::start(
                move |all| listed.post(Listed(all)),
                move |text| log.log(&text),
            ));
        }
    }

    /// Comes back in so many seconds.
    fn hold(&mut self, seconds: f64) {
        if !std::mem::replace(&mut self.holding, true) {
            let host = self.host.clone();
            thread::spawn(move || {
                thread::sleep(Duration::from_secs_f64(seconds + 0.02));
                host.post(Expired);
            });
        }
    }

    /// What was set is held on to for a moment, and then Windows is believed again.
    fn expire(&mut self) {
        self.holding = false;
        match self.sound.wait(self.now()) {
            Some(wait) if wait > 0.0 => self.hold(wait),
            Some(_) => {
                self.sound.believe();
                if let Some(devices) = &self.devices {
                    devices.ask();
                }
            }
            None => {}
        }
    }

    fn click(&mut self, does: &str) {
        let Some((what, id)) = does.split_once(' ') else {
            return;
        };
        match what {
            "mute" => {
                let on = self.sound.mute(id);
                if !self.host.pretend(does)
                    && let Some((devices, on)) = self.devices.as_ref().zip(on)
                {
                    devices.mute(id, on);
                }
            }
            "use" => {
                if self.sound.choose(id)
                    && !self.host.pretend(does)
                    && let Some(devices) = &self.devices
                {
                    devices.choose(id);
                }
            }
            "unfold" => self.sound.unfold(id),
            _ => {}
        }
    }

    fn slide(&mut self, id: &str, value: f32) {
        let now = self.now();
        let Some((percent, heard)) = self.sound.set(id, value, now) else {
            return;
        };
        if self.host.pretend(&format!("level {id} {percent}")) {
            return;
        }
        if let Some(devices) = &self.devices {
            devices.set(id, percent);
            if heard {
                devices.mute(id, false);
            }
            self.hold(0.5);
        }
    }
}

impl Widget for Volume {
    fn options(&mut self, options: &Value) {
        self.step = options["scrollStep"].as_f64().unwrap_or(5.0) as f32;
        self.wave = options["wave"] == true;
    }

    fn wanted(&mut self, on_bar: bool, open: bool) {
        if on_bar {
            self.speaker();
        }
        if !open {
            (self.devices, self.sound) = (None, Sound::default());
        } else if !self.sound.known && self.devices.is_none() {
            self.open();
        }
    }

    fn told(&mut self, news: News) {
        let news = match news.downcast::<Heard>() {
            Ok(heard) => return self.level = heard.0,
            Err(news) => news,
        };
        match news.downcast::<Listed>() {
            // They can still come after what wanted them has closed.
            Ok(listed) if self.devices.is_some() => {
                let now = self.now();
                self.sound.take(listed.0, now);
            }
            Ok(_) => {}
            Err(news) if news.is::<Expired>() => self.expire(),
            Err(_) => {}
        }
    }

    fn face(&self) -> Option<Face> {
        let Level { percent, muted } = self.level?;
        let symbol = match percent {
            _ if muted => Symbol::SpeakerOff,
            0 => Symbol::SpeakerOff,
            1..=33 => Symbol::Speaker(0),
            34..=66 => Symbol::Speaker(1),
            _ => Symbol::Speaker(2),
        };
        // As plain as the text, so that it doesn't read as a warning. Muted is worth one, and stays the crossed speaker under
        // the pointer, or nobody would see what their click did.
        let ink = if muted { Ink::Start } else { Ink::Text };
        Some(Face::Bare { symbol, number: percent, ink, alert: muted })
    }

    fn idle(&self) -> &'static str {
        "there's nothing to play sound on"
    }

    fn ready(&self) -> bool {
        self.sound.known
    }

    fn sheet(&self, rem: f32) -> Sheet {
        self.sound.sheet(rem, self.wave)
    }

    fn input(&mut self, input: Input) -> Done {
        match input {
            Input::Middle | Input::Key("mute") => self.mute(),
            Input::Wheel(steps) if steps != 0 => self.turn(steps as f32, "wheel"),
            Input::Key("up") => self.turn(1.0, "keys.volumeUp"),
            Input::Key("down") => self.turn(-1.0, "keys.volumeDown"),
            Input::Act { does, .. } => self.click(does),
            Input::Slide { does, value, .. } => {
                if let Some(id) = does.strip_prefix("level ") {
                    self.slide(id, value);
                }
            }
            _ => {}
        }
        Done::Nothing
    }

    fn status(&self) -> Value {
        match self.level {
            Some(Level { percent, muted }) => json!({ "percent": percent, "muted": muted }),
            None => json!({}),
        }
    }
}
