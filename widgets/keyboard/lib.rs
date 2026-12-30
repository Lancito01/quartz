//! The keyboard layout of the window in front.

use quartz_widget::{
    Face, Host, News, Widget,
    json::{Value, json},
    private::keyboard,
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

/// Windows tells nobody else when someone changes theirs, so it's asked.
const EVERY: Duration = Duration::from_millis(500);

pub struct Keyboard {
    host: Host,
    long: bool,
    /// Like `en-US`, empty until it's known.
    layout: String,
    /// Stops the asking, while there is one.
    asking: Option<Arc<AtomicBool>>,
}

/// What the asking found.
struct Layout(String);

pub fn make(host: Host) -> Keyboard {
    Keyboard { host, long: false, layout: String::new(), asking: None }
}

/// How a layout like `en-US` is written.
pub fn name(layout: &str, long: bool) -> String {
    match long {
        true => layout.into(),
        false => layout.split('-').next().unwrap_or_default().to_uppercase(),
    }
}

impl Keyboard {
    fn ask(&mut self) {
        if let Some(layout) = keyboard::layout() {
            self.layout = layout;
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.asking = Some(stop.clone());
        let (host, mut last) = (self.host.clone(), self.layout.clone());
        thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                thread::sleep(EVERY);
                if let Some(layout) = keyboard::layout().filter(|layout| *layout != last) {
                    last.clone_from(&layout);
                    host.post(Layout(layout));
                }
                // With only one there's nothing more to learn, so nothing is left running.
                if !last.is_empty() && !keyboard::can_change() {
                    break;
                }
            }
        });
    }
}

impl Widget for Keyboard {
    fn options(&mut self, options: &Value) {
        self.long = options["format"] == "layout";
    }

    fn wanted(&mut self, on_bar: bool, _open: bool) {
        if !on_bar || !(self.layout.is_empty() || keyboard::can_change()) {
            if let Some(stop) = self.asking.take() {
                stop.store(true, Ordering::Relaxed);
            }
        // The thread holds the other one, for as long as it asks.
        } else if !self.asking.as_ref().is_some_and(|stop| Arc::strong_count(stop) > 1) {
            self.ask();
        }
    }

    fn told(&mut self, news: News) {
        // One from an asking that was stopped is as good as any: it's the newest.
        if let Ok(layout) = news.downcast::<Layout>() {
            self.layout = layout.0;
        }
    }

    fn face(&self) -> Option<Face> {
        let text = name(&self.layout, self.long);
        (!self.layout.is_empty()).then_some(Face::Words { text })
    }

    fn idle(&self) -> &'static str {
        "there's only one"
    }

    fn status(&self) -> Value {
        json!({ "layout": self.layout })
    }
}
