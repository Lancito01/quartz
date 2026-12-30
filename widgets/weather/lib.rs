//! The weather: the sky and how warm it is, where the owner says or where their address is.

pub mod answers;
pub mod detail;
pub mod forecast;
pub mod map;
pub mod sheet;

use answers::{Place, Unit, Whereabouts, temperature};
use detail::{Detail, FRESH};
use forecast::{Forecast, Known, Services};
use std::{
    thread,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use quartz_widget::{
    Done, Face, Host, Input, News, Symbol, Widget,
    flyout::{Ink, Sheet},
    json::{Value, json},
};

pub struct Weather {
    host: Host,
    typed: String,
    by_address: bool,
    unit: Unit,
    /// Only there once the weather was wanted, with where it was last told to look.
    forecast: Option<Forecast>,
    looked: Option<Whereabouts>,
    known: Known,
    open: bool,
    /// When it was opened, in seconds since 1970. The time on the map's line stays that while it's open.
    since: i64,
    /// What the flyout shows, where it's of and when it came.
    detail: Option<(Place, Instant, Result<Detail, String>)>,
    /// Where it's being asked about.
    asking: Option<Place>,
}

/// What the flyout asked for.
struct Fetched(Place, Result<Detail, String>);
/// An asking is over, however it went: without the rain it would else count as going on for good.
struct Asked(Place);

pub fn make(host: Host) -> Weather {
    Weather {
        host,
        typed: String::new(),
        by_address: false,
        unit: Unit::default(),
        forecast: None,
        looked: None,
        known: Known::default(),
        open: false,
        since: 0,
        detail: None,
        asking: None,
    }
}

impl Weather {
    fn whereabouts(&self) -> Option<Whereabouts> {
        Whereabouts::of(&self.typed, self.by_address)
    }

    /// What the flyout has of where the weather is now.
    fn detail(&self) -> Option<&(Place, Instant, Result<Detail, String>)> {
        self.detail.as_ref().filter(|one| Some(&one.0) == self.known.at.as_ref())
    }

    /// Asks for what the flyout shows, while it's open and what's there is old or of elsewhere.
    fn fetch(&mut self) {
        let Some(place) = self.known.at.clone().filter(|_| self.open) else {
            return;
        };
        // A failure stands until it's opened again: it's asked here after every piece of news, which it would be one of.
        let fresh = self.detail().is_some_and(|one| one.1.elapsed() < FRESH);
        if fresh || self.asking.as_ref() == Some(&place) {
            return;
        }
        self.asking = Some(place.clone());
        // The map stays, as long as it's of the same place.
        let tiles = self.detail().and_then(|one| one.2.as_ref().ok()).map(|detail| detail.tiles.clone());
        let (host, net) = (self.host.clone(), self.host.net());
        thread::spawn(move || {
            let report = |result: Result<Detail, String>| {
                if let Err(why) = &result {
                    host.log(&format!("weather: {why}"));
                }
                host.post(Fetched(place.clone(), result));
            };
            detail::ask(&*net, &Services::new(), &place, tiles.unwrap_or_default(), report);
            host.post(Asked(place));
        });
    }

    fn degrees(&self) -> Option<String> {
        Some(temperature(self.known.reading?.celsius, self.unit))
    }
}

impl Widget for Weather {
    fn options(&mut self, options: &Value) {
        self.typed = options["place"].as_str().unwrap_or_default().to_owned();
        self.by_address = options["findByIp"] == true;
        self.unit = match options["unit"].as_str() {
            Some("fahrenheit") => Unit::Fahrenheit,
            _ => Unit::Celsius,
        };
    }

    fn wanted(&mut self, on_bar: bool, open: bool) {
        let here = self.whereabouts();
        if here.is_none() {
            self.known = Known::default();
        }
        // As it's opened anew: a failure is tried again, and the map moves from its start.
        if open && !self.open {
            self.detail.take_if(|one| one.2.is_err());
            let now = SystemTime::now().duration_since(UNIX_EPOCH);
            self.since = now.map_or(0, |since| since.as_secs() as i64);
        }
        self.open = open;
        self.fetch();
        let wanted = here.filter(|_| on_bar || open);
        if wanted == self.looked {
            return;
        }
        self.looked = wanted;
        let host = &self.host;
        let forecast = self.forecast.get_or_insert_with(|| {
            let (post, log) = (host.clone(), host.clone());
            Forecast::start(
                host.net(),
                Services::new(),
                move |known| post.post(known),
                move |text| log.log(&text),
            )
        });
        forecast.look(self.looked.clone());
    }

    fn told(&mut self, news: News) {
        let news = match news.downcast::<Known>() {
            Ok(known) => {
                if self.whereabouts().is_some() {
                    self.known = *known;
                    self.fetch();
                }
                return;
            }
            Err(news) => news,
        };
        let news = match news.downcast::<Asked>() {
            Ok(asked) => {
                self.asking.take_if(|of| *of == asked.0);
                return;
            }
            Err(news) => news,
        };
        if let Ok(fetched) = news.downcast::<Fetched>() {
            let Fetched(place, result) = *fetched;
            self.detail = Some((place, Instant::now(), result));
        }
    }

    fn face(&self) -> Option<Face> {
        let reading = self.known.reading?;
        Some(Face::Label {
            symbol: Symbol::Sky(reading.sky, reading.day),
            text: self.degrees()?,
            ink: Ink::Sky,
        })
    }

    fn idle(&self) -> &'static str {
        match self.whereabouts() {
            None => "no place is set for it",
            Some(_) => "it isn't known yet",
        }
    }

    /// It opens at once: its skeleton has the shape of what's to come, so nothing grows under the pointer.
    fn ready(&self) -> bool {
        self.known.at.is_some()
    }

    fn sheet(&self, rem: f32) -> Sheet {
        let place = self.known.place.as_ref().and_then(|place| place.as_ref().ok());
        let detail = self.detail().map(|one| &one.2);
        sheet::sheet(place.map_or("", String::as_str), detail, self.unit, self.since, rem)
    }

    fn input(&mut self, input: Input) -> Done {
        match input {
            Input::Middle => {
                let other = match self.unit {
                    Unit::Celsius => "fahrenheit",
                    Unit::Fahrenheit => "celsius",
                };
                return Done::Set("unit".into(), json!(other));
            }
            Input::Woke => {
                if let Some(forecast) = &self.forecast {
                    forecast.woke();
                }
            }
            _ => {}
        }
        Done::Nothing
    }

    fn notes(&self) -> Vec<(&'static str, String, bool)> {
        let (said, wrong) = match (&self.known.place, self.whereabouts()) {
            (_, None) => ("Nothing is looked up without one".into(), false),
            (Some(Ok(place)), _) => (place.clone(), false),
            (Some(Err(error)), _) => (error.clone(), true),
            (None, _) => ("Looking it up".into(), false),
        };
        vec![("place", said, wrong)]
    }

    fn status(&self) -> Value {
        let place = self.known.place.as_ref();
        json!({
            "now": self.degrees(),
            "place": place.and_then(|place| place.as_ref().ok()),
            "problem": place.and_then(|place| place.as_ref().err()),
        })
    }
}
