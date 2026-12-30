//! The weather's flyout on the screen, against a stand-in for the services. No real one is asked.

#[path = "../../../../crates/platform/tests/server/web.rs"]
#[allow(dead_code)]
mod web;

use crate::common::*;
use serde_json::{Value, json};
use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};

/// The weather now and ahead, with rain, clouds and clear spells in it.
fn forecast() -> String {
    let hours: Vec<u32> = (0..12).map(|at| (14 + at) % 24).collect();
    let dates = ["12-30", "12-31", "01-01", "01-02", "01-03", "01-04", "01-05"];
    let year = |at: usize| if at < 2 { 2026 } else { 2027 };
    json!({
        "current": {"time": "2026-12-30T14:00", "temperature_2m": 22.4, "weather_code": 3, "is_day": 1,
            "wind_speed_10m": 12.3, "wind_gusts_10m": 21.0, "wind_direction_10m": 138},
        "hourly": {
            "time": hours.iter().map(|hour| format!("2026-12-30T{hour:02}:00")).collect::<Vec<_>>(),
            "temperature_2m": [22, 22, 22, 21, 20, 21, 19, 18, 17, 17, 16, 16],
            "weather_code": [3, 61, 3, 2, 0, 0, 95, 63, 3, 2, 0, 0],
            "is_day": [1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0],
            "precipitation_probability": [5, 20, 0, 0, 0, 0, 80, 55, 10, 0, 0, 0],
        },
        "daily": {
            "time": dates.iter().enumerate().map(|(at, date)| format!("{}-{date}", year(at))).collect::<Vec<_>>(),
            "weather_code": [61, 0, 2, 0, 3, 95, 0],
            "temperature_2m_max": [25, 28, 31, 31, 31, 33, 31],
            "temperature_2m_min": [15, 12, 15, 18, 19, 19, 21],
            "precipitation_probability_max": [55, 0, 0, 0, 0, 40, 5],
        },
    })
    .to_string()
}

/// A band of rain over the map that moves down to the left.
fn rain() -> String {
    let points = (0..96).map(|point| {
        let (column, row) = (f64::from(point % 12), f64::from(point / 12));
        let hourly: Vec<f64> = (0..9)
            .map(|hour| {
                let from = (column + row * 1.5 - 14.0 + f64::from(hour) * 1.6).abs();
                (9.0 - from * 2.5).max(0.0)
            })
            .collect();
        let cloud: Vec<f64> = hourly.iter().map(|rain| if *rain > 0.0 { 100.0 } else { column * 6.0 }).collect();
        let time: Vec<String> = (14..23).map(|hour| format!("2026-12-30T{hour}:00")).collect();
        json!({"hourly": {"time": time, "precipitation": hourly, "cloud_cover": cloud}})
    });
    Value::Array(points.collect()).to_string()
}

fn part<'a>(status: &'a Value, id: &str) -> Option<&'a Value> {
    let parts = status["flyout"]["parts"].as_array()?;
    parts.iter().find(|part| part["id"] == id)
}

#[test]
fn a_click_shows_the_days_ahead_and_a_map() {
    let _alone = alone();
    let web = web::Web::start();
    // The place itself first: the grid of the rain is north of it.
    web.answer("/v1/forecast?latitude=59.91&", 200, &forecast());
    web.answer("/v1/forecast?latitude=6", 200, &rain());
    let port = web.port.to_string();
    let bar = Running::start(46, &[("QUARTZ_PRETEND", "pointer"), ("QUARTZ_WEATHER_PORT", &port)]);
    bar.until("the bar", |_| true);
    assert!(web.asked().is_empty(), "it asked without a place");
    bar.set("weather.place", "59.91, 10.75");
    bar.until("the weather", |s| s["weather"]["now"] == "22°C" && s["weather"]["shown"] == true);
    bar.settled();
    // The hours ahead and the map are asked for by the flyout alone.
    assert_eq!(web.paths().len(), 1);

    let (x, _) = bar.middle(Some("weather"));
    web.hold(std::time::Duration::from_millis(3500));
    let at = LPARAM(((20_isize) << 16) | ((x - numbers(&bar.status()["window"])[0]) as isize & 0xffff));
    for message in [WM_LBUTTONDOWN, WM_LBUTTONUP] {
        unsafe { PostMessageW(Some(bar.input()), message, WPARAM(0), at).unwrap() };
    }
    // Until the answer is there its shape is.
    bar.until("waiting", |s| part(s, "now tile").is_some() && part(s, "place").is_none());
    bar.picture("loading");
    web.hold(std::time::Duration::ZERO);
    let rained = || web.paths().iter().any(|path| path.starts_with("/v1/forecast?latitude=6"));
    bar.soon("the rain asked for", rained);
    // Only parts with a name are listed: these are all the hours and days there are room for.
    let status = bar.until("all of it", |s| part(s, "day 6 name").is_some() && part(s, "map").is_some());
    assert!(part(&status, "hour 7").is_some() && part(&status, "hour 8").is_none());
    // No scrolling: all of it is within the flyout.
    let [_, top, _, height] = numbers(&status["flyout"]["window"]);
    let [_, map, _, tall] = numbers(&part(&status, "map").unwrap()["place"]);
    assert!(map + tall <= top + height, "{map} {tall} {top} {height}");
    let squares = web.paths().iter().filter(|path| path.starts_with("/8/")).count();
    assert!((2..=6).contains(&squares), "{squares}");
    bar.settled();
    // The rain is on its way through.
    std::thread::sleep(std::time::Duration::from_millis(1500));
    bar.picture("flyout");

    // The line is dragged to half way, stays there for a while after it's let go, and goes on.
    let status = bar.status();
    let [x, y, width, height] = numbers(&part(&status, "map").unwrap()["place"]);
    let [left, top, ..] = numbers(&status["flyout"]["window"]);
    let window = handle(&status["flyout"]["handle"]);
    let send = |message, across: i32| {
        let at = LPARAM((((y + height - 18 - top) as isize) << 16) | ((x + across - left) as isize & 0xffff));
        unsafe { PostMessageW(Some(window), message, WPARAM(0), at).unwrap() };
    };
    let wait = |millis| std::thread::sleep(std::time::Duration::from_millis(millis));
    send(WM_LBUTTONDOWN, width / 3);
    send(WM_MOUSEMOVE, width / 2);
    wait(300);
    bar.picture("held");
    send(WM_LBUTTONUP, width / 2);
    wait(1000);
    bar.picture("still-held");
    wait(3500);
    bar.picture("going-on");
}
