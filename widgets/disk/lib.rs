//! How full a drive is, as a dial, and every drive on the flyout. It reads Windows, so it's built in only.

pub mod sheet;

use quartz_widget::{
    Face, Host, Input, News, Widget,
    flyout::Sheet,
    json::{Value, json},
    private::{
        load::{Meter, Wanted},
        system::{self, Disk, Watch},
    },
};

pub struct Dial {
    host: Host,
    drive: String,
    high: f32,
    percent: Option<u8>,
    on_bar: bool,
    /// While the flyout is there, who reads and what was found.
    source: Option<Watch>,
    disks: Option<Vec<Disk>>,
}

/// What its thread found.
struct Found(Vec<Disk>);

fn read(drive: &str) -> u8 {
    Meter::default().read(&Wanted { disk: Some(drive.into()), ..Wanted::default() }).disk
}

pub fn make(host: Host) -> Dial {
    Dial { host, drive: String::new(), high: 90.0, percent: None, on_bar: false, source: None, disks: None }
}

/// The dial, in the warning colour from `high` percent.
pub fn face(percent: u8, high: f32) -> Face {
    let alert = f32::from(percent) >= high;
    let color = if alert { "disk-high-usage" } else { "disk" };
    Face::Gauge { color: color.into(), percent, alert, symbol: None }
}

impl Widget for Dial {
    fn options(&mut self, options: &Value) {
        self.high = options["highUsage"].as_f64().unwrap_or(90.0) as f32;
        let drive = options["mountPoint"].as_str().unwrap_or("C:\\");
        // A drive is only asked while its dial is there.
        if self.drive != drive {
            self.drive = drive.into();
            self.percent = self.on_bar.then(|| read(drive));
        }
    }

    fn wanted(&mut self, on_bar: bool, open: bool) {
        if on_bar && !self.on_bar {
            self.percent = Some(read(&self.drive));
        }
        self.on_bar = on_bar;
        if !open {
            (self.source, self.disks) = (None, None);
        } else if self.source.is_none() {
            let host = self.host.clone();
            self.source = Some(system::watch_disks(move |all| host.post(Found(all))));
        }
    }

    fn polls(&self) -> bool {
        self.on_bar
    }

    fn told(&mut self, news: News) {
        // It can still come after what wanted it has closed.
        if let (Ok(found), true) = (news.downcast::<Found>(), self.source.is_some()) {
            self.disks = Some(found.0);
        }
    }

    fn face(&self) -> Option<Face> {
        self.percent.map(|percent| face(percent, self.high))
    }

    fn ready(&self) -> bool {
        self.disks.is_some()
    }

    fn sheet(&self, rem: f32) -> Sheet {
        sheet::sheet(self.disks.as_deref().unwrap_or_default(), rem, self.high)
    }

    fn input(&mut self, input: Input) -> quartz_widget::Done {
        if let Input::Tick = input {
            self.percent = Some(read(&self.drive));
        }
        quartz_widget::Done::Nothing
    }

    fn status(&self) -> Value {
        json!({ "percent": self.percent, "reading": self.source.is_some() })
    }
}
