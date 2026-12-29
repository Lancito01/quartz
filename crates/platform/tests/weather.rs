//! The weather, against a stand-in for its services.

#[path = "server/web.rs"]
mod web;

use quartz_core::weather::{Sky, Whereabouts};
use quartz_platform::weather::{Forecast, Weather};
use std::{
    sync::mpsc::{Receiver, RecvTimeoutError, channel},
    time::Duration,
};
use web::{OSLO, Web, weather};

fn next(rx: &Receiver<Weather>) -> Weather {
    rx.recv_timeout(Duration::from_secs(8)).unwrap()
}

#[test]
fn asks_only_what_it_has_to() {
    let web = Web::start();
    // Nothing else runs in this process yet.
    unsafe { std::env::set_var("QUARTZ_WEATHER_PORT", web.port.to_string()) };
    let (tx, rx) = channel();
    let forecast = Forecast::start(move |weather| _ = tx.send(weather), |_| {});
    let quiet = || {
        assert_eq!(
            rx.recv_timeout(Duration::from_millis(400)),
            Err(RecvTimeoutError::Timeout)
        )
    };
    forecast.look(None);
    forecast.woke();
    quiet();
    assert!(web.asked().is_empty(), "it asked without a place");

    web.answer("/v1/search", 200, OSLO);
    web.answer("/v1/forecast", 200, &weather(-3.6, 71, false));
    forecast.look(Some(Whereabouts::Named("oslo".into())));
    assert_eq!(next(&rx), Weather::default());
    let first = next(&rx);
    let reading = first.reading.unwrap();
    assert_eq!(
        (reading.celsius, reading.sky, reading.day),
        (-3.6, Sky::Snow, false)
    );
    assert_eq!(first.place, Some(Ok("Oslo, Norway".into())));
    assert_eq!(
        web.paths(),
        [
            "/v1/search?count=20&language=en&format=json&name=oslo",
            "/v1/forecast?latitude=59.91&longitude=10.75&current=temperature_2m,weather_code,is_day"
        ]
    );
    // Nothing about whose PC this is.
    for request in web.asked() {
        let (_, headers) = request.split_once("\r\n").unwrap();
        for line in headers.lines().filter(|line| !line.is_empty()) {
            let known = [
                "Connection: ",
                "Host: 127.0.0.1",
                "User-Agent: status-bar/1.0",
            ];
            assert!(known.iter().any(|start| line.starts_with(start)), "{line}");
        }
    }

    // Hidden and shown again, or awake again, it still knows.
    forecast.look(None);
    forecast.look(Some(Whereabouts::Named("oslo".into())));
    assert_eq!(next(&rx), first);
    forecast.woke();
    quiet();
    assert_eq!(web.asked().len(), 2);

    // Another place: what was there is gone at once, and a failure says why.
    web.answer("/v1/forecast", 500, "");
    forecast.look(Some(Whereabouts::At(1.0, 2.0)));
    assert_eq!(next(&rx), Weather::default());
    let failed = next(&rx);
    assert_eq!(failed.reading, None);
    assert!(failed.place.unwrap().unwrap_err().contains("500"));
    web.answer("/v1/search", 200, r#"{"generationtime_ms":0.4}"#);
    forecast.look(Some(Whereabouts::Named("Nowhere".into())));
    assert_eq!(next(&rx), Weather::default());
    let unknown = next(&rx).place.unwrap();
    assert_eq!(unknown.unwrap_err(), "No place has that name");

    // By the address only when that's what was asked for.
    assert!(!web.paths().iter().any(|path| path.contains("/ip/")));
    web.answer(
        "/v1/ip/geo.json",
        200,
        r#"{"latitude":"47.3769","longitude":"8.5417","city":"Zurich","country":"Switzerland"}"#,
    );
    web.answer("/v1/forecast", 200, &weather(8.0, 0, true));
    forecast.look(Some(Whereabouts::ByAddress));
    assert_eq!(next(&rx), Weather::default());
    let found = next(&rx);
    assert_eq!(found.place, Some(Ok("Zurich, Switzerland".into())));
    assert!(
        web.paths()
            .last()
            .unwrap()
            .contains("latitude=47.38&longitude=8.54&")
    );
}
