//! What the flyout makes of the answers: days, temperatures, the map's squares and the rain.

use crate::widgets::weather::code::{
    answers::{Place, Unit},
    detail::read,
    map,
    sheet::{compass, sheet, warmth, weekday},
};
use quartz_widget::color::Rgb;

#[test]
fn says_days_and_directions() {
    let days = ["2026-12-30", "2027-01-01", "2024-02-29", "2000-03-01"].map(weekday);
    assert_eq!(days, ["Wed", "Fri", "Thu", "Wed"]);
    assert_eq!([0.0, 138.0, 359.0, 270.0].map(compass), ["N", "SE", "N", "W"]);
    assert_eq!([map::clock(0), map::clock(12), map::clock(23)], ["12 AM", "12 PM", "11 PM"]);
    // Now, then every 10 minutes, with each hour on its picture.
    let times = map::times(11 * 60 + 42, 3);
    assert_eq!(times.len(), 13);
    assert_eq!([&times[0], &times[3], &times[6], &times[12]], ["11:42 AM", "11:50 AM", "12:00 PM", "1:00 PM"]);
    assert_eq!([map::time(5), map::time(11 * 60 + 42), map::time(13 * 60)], ["12:05 AM", "11:42 AM", "1:00 PM"]);
    assert_eq!((warmth(-40.0), warmth(60.0)), (Rgb(0x5b6ee1), Rgb(0xe8453c)));
}

#[test]
fn the_map_is_the_squares_around_the_place() {
    let at = |latitude, longitude| Place {
        name: String::new(),
        latitude,
        longitude,
    };
    let squares = map::squares(&at(51.5, -0.13));
    assert!((2..=6).contains(&squares.len()), "{squares:?}");
    // Together they cover the view.
    let covered = |x: f32, y: f32| squares.iter().any(|(at, _)| at.contains(x, y));
    assert!(covered(0.0, 0.0) && covered(map::WIDE as f32 - 1.0, map::HIGH as f32 - 1.0));
    // Where the world is sewn up, the numbers go round.
    let over = map::squares(&at(0.0, 179.99));
    assert!(over.iter().any(|one| one.1.starts_with("/8/0/")) && over.iter().any(|one| one.1.starts_with("/8/255/")));
    let path = map::rain_path(&at(51.5, -0.13));
    let asked = path.split("latitude=").nth(1).and_then(|rest| rest.split('&').next()).unwrap();
    assert_eq!(asked.split(',').count(), (map::COLUMNS * map::ROWS) as usize);
}

#[test]
fn dry_shows_the_ground_and_more_rain_goes_further_up() {
    assert_eq!((map::value(0.0, 0.0), map::value(0.0, 100.0)), (0, 60));
    let rain = [0.05, 0.5, 2.0, 6.0, 40.0].map(|millimetres| map::value(millimetres, 100.0));
    assert!(rain.is_sorted() && rain[0] > 60 && rain[4] == 255, "{rain:?}");
    assert_eq!(map::read_rain("[]"), None);
}

#[test]
fn an_answer_with_holes_is_none_and_one_cut_short_keeps_the_days_it_has() {
    let good = r#"{"current":{"time":"2026-12-30T14:00","temperature_2m":2,"weather_code":3,"is_day":1,
        "wind_speed_10m":1,"wind_gusts_10m":2,"wind_direction_10m":3},
        "hourly":{"time":["2026-12-30T14:00"],"temperature_2m":[2],"weather_code":[3],"is_day":[1],
        "precipitation_probability":[null]},
        "daily":{"time":["2026-12-30","2026-12-31"],"weather_code":[3,null],"temperature_2m_max":[4,null],
        "temperature_2m_min":[1,null],"precipitation_probability_max":[10,null]}}"#;
    let detail = read(good).unwrap();
    assert_eq!((detail.days.len(), detail.hours[0].at, detail.hours[0].chance), (1, 14, 0));
    assert_eq!(read(r#"{"error":true}"#), None);
    let said = |detail| {
        let sheet = sheet("x", detail, Unit::Celsius, 0, 14.0);
        sheet.parts.iter().map(|part| part.name.clone()).collect::<Vec<_>>().concat()
    };
    assert_eq!(said(None), "Looking it up");
    assert!(said(Some(&Err("x".into()))).contains("can't be had"));
}
