//! The processor's dial and its flyout, with the PC itself. It reads Windows, so it's built in only.

pub mod sheet;

use quartz_widget::{
    Face, Host, Input, News, Widget,
    flyout::Sheet,
    graph::History,
    json::{Value, json},
    private::{
        load::{Meter, Wanted},
        system::{self, Of, Reading, Seen, Watch},
    },
};
use std::time::Instant;

pub struct Cpu {
    host: Host,
    high: f32,
    meter: Meter,
    percent: u8,
    history: History,
    since: Instant,
    on_bar: bool,
    /// While the flyout is there, who reads and what was found.
    source: Option<Watch>,
    reading: Option<Reading>,
}

fn read(meter: &mut Meter) -> u8 {
    meter.read(&Wanted { processor: true, ..Wanted::default() }).processor
}

pub fn make(host: Host) -> Cpu {
    let mut meter = Meter::default();
    // The first only starts the counting.
    let percent = read(&mut meter);
    Cpu {
        host,
        high: 80.0,
        meter,
        percent,
        history: History::default(),
        since: Instant::now(),
        on_bar: false,
        source: None,
        reading: None,
    }
}

/// The dial, in the warning colour from `high` percent.
pub fn face(percent: u8, high: f32) -> Face {
    let alert = f32::from(percent) >= high;
    let color = if alert { "cpu-high-usage" } else { "cpu" };
    Face::Gauge { color: color.into(), percent, alert, symbol: None }
}

impl Widget for Cpu {
    fn options(&mut self, options: &Value) {
        self.high = options["highUsage"].as_f64().unwrap_or(80.0) as f32;
    }

    fn wanted(&mut self, on_bar: bool, open: bool) {
        self.on_bar = on_bar;
        if !open {
            (self.source, self.reading) = (None, None);
        } else if self.source.is_none() {
            let host = self.host.clone();
            self.source = Some(system::watch(Of::Processor, move |seen| host.post(seen)));
        }
    }

    fn polls(&self) -> bool {
        self.on_bar
    }

    fn told(&mut self, news: News) {
        let Ok(seen) = news.downcast::<Seen>() else {
            return;
        };
        // It can still come after what wanted it has closed.
        if self.source.is_none() {
            return;
        }
        let now = self.since.elapsed().as_secs_f64();
        // The bar's readings fill the graph while it's there.
        let found = f64::from(seen.reading.processor.round());
        seen.graph(&mut self.history, 0, now, found, self.on_bar);
        self.reading = Some(seen.reading);
    }

    fn face(&self) -> Option<Face> {
        Some(face(self.percent, self.high))
    }

    fn ready(&self) -> bool {
        self.reading.is_some()
    }

    fn sheet(&self, rem: f32) -> Sheet {
        self.reading.as_ref().map_or_else(Sheet::default, |reading| sheet::sheet(reading, &self.history, rem, self.high))
    }

    fn input(&mut self, input: Input) -> quartz_widget::Done {
        if let Input::Tick = input {
            self.percent = read(&mut self.meter);
            if !system::pretended() {
                self.history.push(self.since.elapsed().as_secs_f64(), [self.percent.into(), 0.0]);
            }
        }
        quartz_widget::Done::Nothing
    }

    fn status(&self) -> Value {
        json!({ "percent": self.percent, "reading": self.source.is_some() })
    }
}
