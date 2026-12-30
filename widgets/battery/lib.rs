//! The battery's dial and its flyout, on a PC that has one. It reads Windows, so it's built in only.

pub mod sheet;

use quartz_widget::{
    Face, Host, Input, News, Symbol, Widget,
    flyout::Sheet,
    json::{Value, json},
    private::{
        load,
        system::{self, Of, Reading, Seen, Watch},
    },
};

pub struct Charge {
    host: Host,
    mid: f32,
    low: f32,
    /// Its charge, and whether it's charging. None without a battery.
    battery: Option<(u8, bool)>,
    on_bar: bool,
    /// While the flyout is there, who reads and what was found.
    source: Option<Watch>,
    reading: Option<Reading>,
}

fn read() -> Option<(u8, bool)> {
    match system::stand_in() {
        Some((reading, ..)) => reading.battery.map(|one| (one.charge, one.plugged)),
        None => load::battery(),
    }
}

pub fn make(host: Host) -> Charge {
    Charge { host, mid: 50.0, low: 20.0, battery: read(), on_bar: false, source: None, reading: None }
}

/// The dial of a charge, and whether it's charging: in the colour of how much there is up to `mid` and `low` percent.
pub fn face((percent, charging): (u8, bool), mid: f32, low: f32) -> Face {
    let charge = f32::from(percent);
    let (color, alert) = match () {
        _ if charging => ("battery-good", false),
        _ if charge <= low => ("battery-low", true),
        _ if charge <= mid => ("battery-mid", true),
        _ => ("battery-good", false),
    };
    let symbol = charging.then_some(Symbol::Charging);
    Face::Gauge { color: color.into(), percent, alert, symbol }
}

impl Widget for Charge {
    fn options(&mut self, options: &Value) {
        self.mid = options["midCharge"].as_f64().unwrap_or(50.0) as f32;
        self.low = options["lowCharge"].as_f64().unwrap_or(20.0) as f32;
    }

    fn wanted(&mut self, on_bar: bool, open: bool) {
        if on_bar && !self.on_bar {
            self.battery = read();
        }
        self.on_bar = on_bar;
        if !open {
            (self.source, self.reading) = (None, None);
        } else if self.source.is_none() {
            let host = self.host.clone();
            self.source = Some(system::watch(Of::Battery, move |seen| host.post(seen)));
        }
    }

    /// Also without one: it can be plugged in.
    fn polls(&self) -> bool {
        self.on_bar
    }

    fn told(&mut self, news: News) {
        // It can still come after what wanted it has closed.
        if let (Ok(seen), true) = (news.downcast::<Seen>(), self.source.is_some()) {
            self.reading = Some(seen.reading);
        }
    }

    fn face(&self) -> Option<Face> {
        self.battery.map(|battery| face(battery, self.mid, self.low))
    }

    fn idle(&self) -> &'static str {
        "this PC has none"
    }

    fn ready(&self) -> bool {
        self.reading.is_some()
    }

    fn sheet(&self, rem: f32) -> Sheet {
        let battery = self.reading.as_ref().and_then(|reading| reading.battery.as_ref());
        sheet::sheet(battery, rem, self.low)
    }

    fn input(&mut self, input: Input) -> quartz_widget::Done {
        if let Input::Tick = input {
            self.battery = read();
        }
        quartz_widget::Done::Nothing
    }

    fn status(&self) -> Value {
        json!({ "charge": self.battery.map(|(charge, _)| charge), "reading": self.source.is_some() })
    }
}
