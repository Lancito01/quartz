//! Philips Hue lights: connecting to their bridge, what the bar shows of them, and what's done to them.

pub mod bridge;
pub mod sheet;

use bridge::{Answer, Ask, Bridge, Hue, pair};
use quartz_widget::{
    Done, Face, Host, Input, News, Widget,
    flyout::Sheet,
    json::{self, Value, json},
    net::Net,
};
use sheet::{Do, Light, Shown, Target};
use std::{thread, time::Duration};

pub struct Lights {
    host: Host,
    /// The address in the settings, or empty.
    typed: String,
    /// What was kept of a bridge that gave us a key.
    bridge: Option<Bridge>,
    /// Only there while the bar or a flyout shows the lights.
    source: Option<Hue>,
    lights: Vec<Light>,
    /// How many changes have been asked of the source.
    asked: u64,
    /// Whether the bridge has answered since the source started, even if it refused.
    known: bool,
    trouble: Option<String>,
    /// What the flyout shows in full, if that's not the list.
    page: Option<Target>,
    /// What was chosen on that page.
    shown: Shown,
    open: bool,
    /// While a key is being asked for.
    pairing: bool,
    /// What came of connecting, and whether that's something wrong.
    said: Option<(String, bool)>,
}

pub fn make(host: Host) -> Lights {
    Lights {
        typed: String::new(),
        bridge: host.kept().and_then(|text| read_bridge(&text)),
        host,
        source: None,
        lights: Vec::new(),
        asked: 0,
        known: false,
        trouble: None,
        page: None,
        shown: Shown::default(),
        open: false,
        pairing: false,
        said: None,
    }
}

/// Instead of a real bridge, for a test or a copy that could be one: the address of a stand-in, from `QUARTZ_HUE`.
fn stand_in() -> Option<String> {
    std::env::var("QUARTZ_HUE").ok()
}

fn read_bridge(text: &str) -> Option<Bridge> {
    let kept: Value = json::from_str(text).ok()?;
    let text = |name: &str| kept[name].as_str().map(str::to_owned);
    Some(Bridge {
        address: text("address")?,
        key: text("key")?,
    })
}

/// How long there is to press the button on the bridge.
const TRIES: u32 = 30;

fn connect(net: &dyn Net, address: Option<String>) -> Result<Bridge, String> {
    let found = || {
        net.mdns("_hue._tcp.local", Duration::from_secs(3))
            .ok()?
            .into_iter()
            .next()
    };
    let address = address
        .or_else(found)
        .ok_or("No bridge was found. Its address can be typed above")?;
    for _ in 0..TRIES {
        if let Some(key) = pair(net, &address)? {
            return Ok(Bridge { address, key });
        }
        thread::sleep(Duration::from_secs(1));
    }
    Err("The button on the bridge wasn't pressed in time".into())
}

/// What came of asking for a key.
struct Paired(Result<Bridge, String>);

impl Lights {
    /// The bridge to talk to, with the address the settings have if there's one.
    fn target(&self) -> Option<Bridge> {
        let mut bridge = self.bridge.clone()?;
        if !self.host.is_real() {
            bridge.address = stand_in()?;
        } else if !self.typed.is_empty() {
            bridge.address.clone_from(&self.typed);
        }
        Some(bridge)
    }

    /// Talks to the bridge only while something shows its lights.
    fn look(&mut self, on_bar: bool) {
        let wanted = self.target().filter(|_| on_bar || self.open);
        if wanted.is_none() {
            (self.source, self.known) = (None, false);
        } else if self.source.is_none()
            && let Some(bridge) = wanted
        {
            let host = self.host.clone();
            let net = self.host.net();
            self.asked = 0;
            self.source = Some(Hue::start(net, bridge, move |answer| host.post(answer)));
        }
    }

    fn take(&mut self, (seen, answer): Answer) {
        // It can still come after what wanted it has gone. One asked for before the last change is out of date, and
        // showing it would flick back what was just done.
        if self.source.is_none() || (seen != self.asked && answer.is_ok()) {
            return;
        }
        self.known = true;
        match answer {
            Ok(lights) => (self.lights, self.trouble) = (lights, None),
            Err(why) => {
                if self.trouble.as_ref() != Some(&why) {
                    self.host.log(&why);
                }
                self.trouble = Some(why);
            }
        }
    }

    /// All of them on or off, each as it was.
    fn toggle(&mut self, of: Target) {
        // As what's shown says: it shows at once, and is sent behind it.
        let change = sheet::toggled(&self.lights, &of);
        self.change(of, change);
    }

    fn change(&mut self, of: Target, change: sheet::Change) {
        sheet::apply(&mut self.lights, &of, change);
        if let Some(source) = &self.source {
            self.asked += 1;
            source.send(Ask::Change(of, change, self.asked));
        }
    }

    /// A click on a part of the flyout.
    fn act(&mut self, does: Do) -> Done {
        match does {
            Do::Toggle(of) => self.toggle(of),
            Do::Open(of) => {
                (self.page, self.shown) = (Some(of), Shown::default());
                return Done::ToTop;
            }
            Do::Back => {
                self.page = None;
                return Done::ToTop;
            }
            Do::Swatch(of, at) => {
                if let Some((_, change)) = sheet::SWATCHES.get(at) {
                    // It's shown as what was picked.
                    self.shown.white = None;
                    self.change(of, *change);
                }
            }
            Do::Mode(white) => self.shown.white = Some(white),
            Do::Bright(_) | Do::Wheel(_) | Do::Whites(_) => {}
        }
        Done::Nothing
    }

    /// Connects to a bridge, or forgets the one there is.
    fn connect(&mut self) {
        if self.pairing {
            return;
        }
        if self.bridge.is_some() {
            self.said = self
                .host
                .forget()
                .err()
                .map(|error| (format!("The key can't be forgotten: {error}"), true));
            if self.said.is_none() {
                (self.bridge, self.source, self.known) = (None, None, false);
                self.lights.clear();
                self.host.log("the bridge was forgotten");
            }
            return;
        }
        let typed = (!self.typed.is_empty()).then(|| self.typed.clone());
        let address = if self.host.is_real() {
            typed
        } else if let Some(address) = stand_in() {
            Some(address)
        } else {
            self.said = Some(("Not in a test".into(), true));
            return;
        };
        self.pairing = true;
        self.said = Some(("Press the button on the bridge now".into(), false));
        let host = self.host.clone();
        thread::spawn(move || {
            let got = connect(&*host.net(), address);
            host.post(Paired(got));
        });
    }

    fn paired(&mut self, got: Result<Bridge, String>) {
        self.pairing = false;
        let kept = got.and_then(|bridge| {
            let text = json!({"address": bridge.address, "key": bridge.key}).to_string();
            self.host
                .keep(&text)
                .map_err(|error| format!("The key can't be kept: {error}"))?;
            Ok(bridge)
        });
        match kept {
            Ok(bridge) => {
                self.said = Some((format!("Connected to {}", bridge.address), false));
                self.bridge = Some(bridge);
                self.host.log("a bridge was connected");
            }
            Err(why) => {
                self.host.log(&why);
                self.said = Some((why, true));
            }
        }
    }
}

impl Widget for Lights {
    fn options(&mut self, options: &Value) {
        options["bridge"]
            .as_str()
            .unwrap_or("")
            .trim()
            .clone_into(&mut self.typed);
    }

    fn wanted(&mut self, on_bar: bool, open: bool) {
        let turned = open != self.open;
        if turned {
            (self.open, self.page, self.shown) = (open, None, Shown::default());
        }
        self.look(on_bar);
        if turned && let Some(source) = &self.source {
            source.send(Ask::Watch(open));
            source.send(Ask::Read);
        }
    }

    fn told(&mut self, news: News) {
        match news.downcast::<Answer>() {
            Ok(answer) => self.take(*answer),
            Err(news) => {
                if let Ok(paired) = news.downcast::<Paired>() {
                    self.paired(paired.0);
                }
            }
        }
    }

    /// The ring is how bright they are, in the colour of the first that's on.
    fn face(&self) -> Option<Face> {
        self.bridge.as_ref()?;
        let glance = sheet::glance(&self.lights);
        Some(Face::Ring {
            color: glance.color,
            percent: glance.percent,
            number: glance.percent,
        })
    }

    fn idle(&self) -> &'static str {
        "no bridge is connected"
    }

    fn ready(&self) -> bool {
        self.known
    }

    fn sheet(&self, rem: f32) -> Sheet {
        sheet::sheet(
            &self.lights,
            self.page.as_ref(),
            self.trouble.as_deref(),
            self.host.sign(),
            rem,
            self.shown,
        )
    }

    fn input(&mut self, input: Input) -> Done {
        match input {
            Input::Middle => self.toggle(None),
            Input::Wheel(steps) => {
                for (of, change) in sheet::scrolled(&self.lights, steps) {
                    self.change(of, change);
                }
            }
            Input::Act { does, middle } => match json::from_str::<Do>(does) {
                // The middle button switches a light where it is.
                Ok(does) if middle => {
                    if let Some(of) = does.target() {
                        self.toggle(of.clone());
                    }
                }
                Ok(does) => return self.act(does),
                Err(_) => {}
            },
            Input::Slide { does, value, .. } => {
                let slid = json::from_str(does)
                    .ok()
                    .and_then(|does| sheet::slid(&does, value));
                if let Some((of, change)) = slid {
                    self.change(of, change);
                }
            }
            Input::Point { does, x, y, .. } => {
                let Ok(does) = json::from_str::<Do>(does) else {
                    return Done::Nothing;
                };
                if let Some((of, change)) = sheet::pointed(&does, x, y) {
                    // It stays on what's pointed at, whatever the bridge says meanwhile.
                    let white = matches!(does, Do::Whites(_));
                    self.shown.white = Some(white);
                    if white {
                        self.shown.x = x;
                    }
                    self.change(of, change);
                }
            }
            Input::Button("connect") => self.connect(),
            Input::Button(_) => {}
            // Its thread hears from the bridge again by itself.
            _ => {}
        }
        Done::Nothing
    }

    fn notes(&self) -> Vec<(&'static str, String, bool)> {
        let usual = || {
            let usual = match &self.bridge {
                Some(_) => "Connected",
                None => "Leave empty to have it found",
            };
            (usual.into(), false)
        };
        let (said, wrong) = self.said.clone().unwrap_or_else(usual);
        vec![("bridge", said, wrong)]
    }

    fn button(&self, _id: &str) -> Option<&'static str> {
        Some(match (self.pairing, &self.bridge) {
            (true, _) => "Wait…",
            (false, Some(_)) => "Disconnect",
            (false, None) => "Connect",
        })
    }

    fn status(&self) -> Value {
        json!({
            "connected": self.bridge.is_some(),
            "looking": self.source.is_some(),
            "pairing": self.pairing,
            "lights": self.lights.len(),
            "on": self.lights.iter().filter(|light| light.on && light.reachable).count(),
            "percent": self.face().and_then(|face| match face {
                Face::Ring { percent, .. } => Some(percent),
                _ => None,
            }),
            "trouble": self.trouble,
        })
    }
}
