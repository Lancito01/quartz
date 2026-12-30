//! What comes and goes over the network, and the adapters there are.

pub mod sheet;
mod stand_in;

use quartz_widget::{
    Done, Face, Figure, Host, Input, News, RateUnits, Symbol, Widget,
    flyout::Sheet,
    graph::History,
    json::{Value, json},
    load,
    private::{
        load::{Meter, Network as Rates, Wanted},
        network::{Reader, Reading, Watch},
    },
};
use std::{
    sync::mpsc::{self, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant},
};

/// As often as the other readings of this PC are taken.
const EVERY: Duration = Duration::from_secs(2);
/// The first reading only starts the counting, so the next one comes soon.
const SOON: Duration = Duration::from_millis(250);

pub struct Network {
    host: Host,
    units: RateUnits,
    /// Slower than this many KiB/s is dimmed.
    dim_below: f64,
    /// What the bar shows, once it was read.
    now: Option<Rates>,
    history: History,
    began: Instant,
    /// Reads for the bar while it's there. Dropped, it ends.
    bar: Option<Sender<()>>,
    /// Reads the adapters while the flyout is there or about to be.
    flyout: Option<Watch>,
    reading: Option<Reading>,
}

/// One for the bar.
struct Measured(Rates);

/// One for the flyout, and the rates from before if a stand-in says them.
struct Looked(Reading, Vec<Reading>);

pub fn make(host: Host) -> Network {
    Network {
        host,
        units: RateUnits::Bytes,
        dim_below: 4.0,
        now: None,
        history: History::default(),
        began: Instant::now(),
        bar: None,
        flyout: None,
        reading: None,
    }
}

fn read(meter: &mut Meter) -> Rates {
    meter.read(&Wanted { network: true, ..Wanted::default() }).network
}

impl Network {
    fn now_at(&self) -> f64 {
        self.began.elapsed().as_secs_f64()
    }

    fn measure(&mut self) {
        let mut meter = Meter::default();
        let first = read(&mut meter);
        // No rates yet: those from before stay until the next one.
        self.now.get_or_insert(first).connection = first.connection;
        let (stop, stopped) = mpsc::channel();
        let host = self.host.clone();
        thread::spawn(move || {
            let mut wait = SOON;
            while stopped.recv_timeout(wait) == Err(RecvTimeoutError::Timeout) {
                host.post(Measured(read(&mut meter)));
                wait = EVERY;
            }
        });
        self.bar = Some(stop);
    }

    fn watch(&self) -> Watch {
        let host = self.host.clone();
        let send = move |(reading, past)| host.post(Looked(reading, past));
        match stand_in::file() {
            Some(file) => Watch::start(stand_in::EVERY, move || stand_in::read(&file), send),
            None => {
                let mut reader = Reader::default();
                Watch::start(EVERY, move || (reader.read(), Vec::new()), send)
            }
        }
    }

    fn take(&mut self, reading: Reading, past: Vec<Reading>) {
        // It can still come after what wanted it has closed.
        if self.flyout.is_none() {
            return;
        }
        let now = self.now_at();
        if !past.is_empty() {
            // As if read at the usual times, up to now.
            self.history = History::default();
            let count = past.len();
            for (at, one) in past.into_iter().enumerate() {
                let ago = (count - 1 - at) as f64 * EVERY.as_secs_f64();
                self.history.push(now - ago, [one.down, one.up]);
            }
        } else if self.bar.is_none() || stand_in::file().is_some() {
            self.history.push(now, [reading.down, reading.up]);
        }
        self.reading = Some(reading);
    }
}

impl Widget for Network {
    fn options(&mut self, options: &Value) {
        self.units = match options["units"].as_str() {
            Some("bits") => RateUnits::Bits,
            _ => RateUnits::Bytes,
        };
        self.dim_below = options["dimBelow"].as_f64().unwrap_or(4.0);
    }

    fn wanted(&mut self, on_bar: bool, open: bool) {
        if !on_bar {
            self.bar = None;
        } else if self.bar.is_none() {
            self.measure();
        }
        if !open {
            (self.flyout, self.reading) = (None, None);
        } else if self.flyout.is_none() {
            self.flyout = Some(self.watch());
        }
    }

    fn told(&mut self, news: News) {
        let news = match news.downcast::<Measured>() {
            Ok(rates) => {
                let Measured(rates) = *rates;
                self.now = Some(rates);
                // A stand-in's graph has nothing of this PC in it.
                if self.bar.is_some() && stand_in::file().is_none() {
                    self.history.push(self.now_at(), [rates.down, rates.up]);
                }
                return;
            }
            Err(news) => news,
        };
        if let Ok(looked) = news.downcast::<Looked>() {
            let Looked(reading, past) = *looked;
            self.take(reading, past);
        }
    }

    fn face(&self) -> Option<Face> {
        let now = self.now?;
        let figure = |symbol, bytes: f64| {
            let (number, unit) = load::rate(bytes, self.units);
            Figure { symbol, number, unit: unit.into(), dim: bytes < self.dim_below * 1024.0 }
        };
        let widest = match self.units {
            RateUnits::Bytes => "MiB/s",
            RateUnits::Bits => "Mb/s",
        };
        Some(Face::Figures {
            room: ("8.88".into(), widest.into()),
            figures: vec![figure(Symbol::Down, now.down), figure(Symbol::Up, now.up)],
        })
    }

    fn ready(&self) -> bool {
        self.reading.is_some()
    }

    fn sheet(&self, rem: f32) -> Sheet {
        let sheet = self.reading.as_ref();
        let sheet = sheet.map(|reading| sheet::sheet(reading, &self.history, rem, self.units));
        sheet.unwrap_or_default()
    }

    fn input(&mut self, input: Input) -> Done {
        if let Input::Middle = input {
            let other = match self.units {
                RateUnits::Bytes => "bits",
                RateUnits::Bits => "bytes",
            };
            return Done::Set("units".into(), json!(other));
        }
        Done::Nothing
    }

    fn status(&self) -> Value {
        let now = self.now.unwrap_or_default();
        json!({ "connection": format!("{:?}", now.connection), "down": now.down, "up": now.up })
    }
}
