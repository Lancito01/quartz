//! The thread that asks, against a stand-in for its services.

use crate::widgets::weather::code::{
    answers::{Whereabouts, forecast_path, Place},
    detail,
    forecast::{Forecast, Known, Services, UNKNOWN},
    map,
};
use quartz_widget::{
    Sky,
    net::{Datagram, Net, Request, Response, Socket},
};
use std::{
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

const OSLO: &str = r#"{"results":[{"name":"Oslo","latitude":59.91273,"longitude":10.74609,"country":"Norway","country_code":"NO","admin1":"Oslo"}]}"#;
const SNOW: &str = r#"{"current":{"temperature_2m":-3.6,"weather_code":71,"is_day":0}}"#;

/// Answers by the start of the path, and notes what was asked.
#[derive(Default)]
struct Web {
    answers: Mutex<Vec<(&'static str, u32, &'static str)>>,
    asked: Mutex<Vec<String>>,
}

impl Web {
    fn answer(&self, path: &'static str, status: u32, body: &'static str) {
        let mut answers = self.answers.lock().unwrap();
        answers.retain(|one| one.0 != path);
        answers.push((path, status, body));
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

impl Net for Web {
    fn http(&self, request: &Request) -> Result<Response, String> {
        let path = request.url.strip_prefix("test:").ok_or("elsewhere")?;
        assert!(request.method == "GET" && request.headers.is_empty() && request.body.is_empty());
        self.asked.lock().unwrap().push(path.into());
        let answers = self.answers.lock().unwrap();
        let found = answers.iter().find(|one| path.starts_with(one.0)).ok_or("nobody there")?;
        Ok(Response {
            status: found.1,
            body: found.2.into(),
        })
    }

    fn open(&self, _: &Request, _: Duration) -> Result<(u32, Box<dyn Socket>), String> {
        Err("no".into())
    }

    fn websocket(&self, _: &Request, _: Duration) -> Result<Box<dyn Socket>, String> {
        Err("no".into())
    }

    fn tcp(&self, _: &str, _: u16) -> Result<Box<dyn Socket>, String> {
        Err("no".into())
    }

    fn udp(&self) -> Result<Box<dyn Datagram>, String> {
        Err("no".into())
    }

    fn mdns(&self, _: &str, _: Duration) -> Result<Vec<String>, String> {
        Err("no".into())
    }
}

#[test]
fn asks_only_what_it_has_to() {
    let web = Arc::new(Web::default());
    let services = Services {
        forecast: "test:".into(),
        search: "test:".into(),
        address: "test:".into(),
        tiles: "test:".into(),
    };
    let (tx, rx) = mpsc::channel();
    let forecast = Forecast::start(web.clone(), services, move |known| _ = tx.send(known), |_| {});
    let next = || rx.recv_timeout(Duration::from_secs(8)).unwrap();
    let quiet = || assert!(rx.recv_timeout(Duration::from_millis(400)).is_err());
    forecast.look(None);
    forecast.woke();
    quiet();
    assert!(web.asked().is_empty(), "it asked without a place");

    web.answer("/v1/search", 200, OSLO);
    web.answer("/v1/forecast", 200, SNOW);
    forecast.look(Some(Whereabouts::Named("oslo".into())));
    assert_eq!(next(), Known::default());
    let first = next();
    let reading = first.reading.unwrap();
    assert_eq!((reading.celsius, reading.sky, reading.day), (-3.6, Sky::Snow, false));
    assert_eq!(first.place, Some(Ok("Oslo, Norway".into())));
    let oslo = Place {
        name: String::new(),
        latitude: 59.91273,
        longitude: 10.74609,
    };
    let search = "/v1/search?count=20&language=en&format=json&name=oslo".to_owned();
    assert_eq!(web.asked(), [search, forecast_path(&oslo)]);

    // Hidden and shown again, or awake again, it still knows.
    forecast.look(None);
    forecast.look(Some(Whereabouts::Named("oslo".into())));
    assert_eq!(next(), first);
    forecast.woke();
    quiet();
    assert_eq!(web.asked().len(), 2);

    // Another place: what was there is gone at once, and a failure says why.
    web.answer("/v1/forecast", 500, "");
    forecast.look(Some(Whereabouts::At(1.0, 2.0)));
    assert_eq!(next(), Known::default());
    let failed = next();
    assert_eq!(failed.reading, None);
    assert!(failed.place.unwrap().unwrap_err().contains("500"));
    web.answer("/v1/search", 200, r#"{"generationtime_ms":0.4}"#);
    forecast.look(Some(Whereabouts::Named("Nowhere".into())));
    assert_eq!(next(), Known::default());
    assert_eq!(next().place.unwrap().unwrap_err(), UNKNOWN);

    // By the address only when that's what was asked for.
    assert!(!web.asked().iter().any(|path| path.contains("/ip/")));
    let here = r#"{"latitude":"47.3769","longitude":"8.5417","city":"Zurich","country":"Switzerland"}"#;
    web.answer("/v1/ip/geo.json", 200, here);
    web.answer("/v1/forecast", 200, SNOW);
    forecast.look(Some(Whereabouts::ByAddress));
    assert_eq!(next(), Known::default());
    assert_eq!(next().place, Some(Ok("Zurich, Switzerland".into())));
    assert!(web.asked().last().unwrap().contains("latitude=47.38&longitude=8.54&"));
}

#[test]
fn asking_again_keeps_the_rain_until_the_new_one_is_there() {
    let web = Web::default();
    let body = r#"{"current":{"time":"2026-12-30T14:00","temperature_2m":2,"weather_code":3,"is_day":1,
        "wind_speed_10m":1,"wind_gusts_10m":2,"wind_direction_10m":3},"hourly":{"time":[]},"daily":{"time":[]}}"#;
    web.answer("/v1/forecast", 200, body);
    let services = Services {
        forecast: "test:".into(),
        search: "test:".into(),
        address: "test:".into(),
        tiles: "test:".into(),
    };
    let place = Place {
        name: String::new(),
        latitude: 1.0,
        longitude: 2.0,
    };
    let hour = r#"{"hourly":{"time":["2026-12-30T14:00","","","","","","","",""],
        "precipitation":[1,1,1,1,1,1,1,1,1]}}"#;
    let hour = hour.replace(r#""""#, r#""2026-12-30T15:00""#);
    let rain = format!("[{}]", vec![hour; (map::COLUMNS * map::ROWS) as usize].join(","));
    let mut old = detail::read(body).unwrap();
    old.film = map::read_rain(&rain);
    assert!(old.film.is_some());
    let films = Mutex::new(Vec::new());
    detail::ask(&web, &services, &place, Some(old.clone()), |said| films.lock().unwrap().push(said.unwrap().film));
    // The new rain can't be read here, so the second time there's none.
    assert_eq!(films.into_inner().unwrap(), [old.film, None]);
}
