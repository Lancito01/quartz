//! The map around a place: which squares of OpenStreetMap it's made of, and the rain over it from a grid of forecasts.

use super::answers::{Place, rounded};
use quartz_widget::{
    color::Rgb,
    flyout::Film,
    json::{self, Value},
    Rect,
};
use std::f64::consts::PI;

/// The size of the view, in the pixels of the map at this zoom: about 200 km across at the equator.
pub const WIDE: f64 = 400.0;
pub const HIGH: f64 = 240.0;
const ZOOM: u32 = 8;
const SQUARE: f64 = 256.0;
/// The forecasts the rain is drawn from.
pub const COLUMNS: u32 = 12;
pub const ROWS: u32 = 8;
/// This one and the next 8.
const HOURS: usize = 9;
/// All the hours once, and a moment on the last.
const SECONDS: f32 = 8.0;

fn across() -> f64 {
    SQUARE * f64::from(1u32 << ZOOM)
}

/// Where a place is on the map of the world.
fn point(latitude: f64, longitude: f64) -> (f64, f64) {
    let latitude = latitude.clamp(-85.0, 85.0).to_radians();
    let x = (longitude + 180.0) / 360.0 * across();
    let y = (1.0 - (latitude.tan() + 1.0 / latitude.cos()).ln() / PI) / 2.0 * across();
    (x, y)
}

/// The other way round.
fn place_at(x: f64, y: f64) -> (f64, f64) {
    let longitude = (x / across() * 360.0).rem_euclid(360.0) - 180.0;
    let latitude = (PI * (1.0 - 2.0 * y / across())).sinh().atan().to_degrees();
    (latitude, longitude)
}

/// Where the view starts, with the place in its middle.
fn corner(place: &Place) -> (f64, f64) {
    // Only as exact as what's ever said about where someone is.
    let (x, y) = point(rounded(place.latitude), rounded(place.longitude));
    (x - WIDE / 2.0, y - HIGH / 2.0)
}

/// The squares the view takes, each with where it is on it and where to get it.
pub fn squares(place: &Place) -> Vec<(Rect, String)> {
    let (left, top) = corner(place);
    let count = 1i64 << ZOOM;
    let range = |from: f64, size: f64| (from / SQUARE).floor() as i64..=((from + size - 1.0) / SQUARE).floor() as i64;
    let mut all = Vec::new();
    for row in range(top, HIGH) {
        if !(0..count).contains(&row) {
            continue;
        }
        for column in range(left, WIDE) {
            let at = Rect::new(
                (column as f64 * SQUARE - left) as f32,
                (row as f64 * SQUARE - top) as f32,
                SQUARE as f32,
                SQUARE as f32,
            );
            all.push((at, format!("/{ZOOM}/{}/{row}.png", column.rem_euclid(count))));
        }
    }
    all
}

/// Asks for the rain at the middle of each place of the grid, in one request.
pub fn rain_path(place: &Place) -> String {
    let (left, top) = corner(place);
    let (mut latitudes, mut longitudes) = (Vec::new(), Vec::new());
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            let x = left + (f64::from(column) + 0.5) * WIDE / f64::from(COLUMNS);
            let y = top + (f64::from(row) + 0.5) * HIGH / f64::from(ROWS);
            let (latitude, longitude) = place_at(x, y);
            latitudes.push(rounded(latitude).to_string());
            longitudes.push(rounded(longitude).to_string());
        }
    }
    format!(
        "/v1/forecast?latitude={}&longitude={}&hourly=precipitation,cloud_cover&timezone=auto&forecast_hours={HOURS}",
        latitudes.join(","),
        longitudes.join(",")
    )
}

/// A value of the film: up to 60 it's how cloudy it is where it's dry, and from there how hard it rains.
pub fn value(millimetres: f64, cloud: f64) -> u8 {
    const RAIN: [(f64, f64); 6] = [(0.05, 66.0), (0.2, 80.0), (1.0, 120.0), (3.0, 170.0), (7.0, 215.0), (15.0, 255.0)];
    if millimetres < RAIN[0].0 {
        return (cloud.clamp(0.0, 100.0) * 0.6).round() as u8;
    }
    let above = RAIN.iter().position(|one| one.0 >= millimetres).unwrap_or(RAIN.len() - 1).max(1);
    let ((from, low), (to, high)) = (RAIN[above - 1], RAIN[above]);
    let part = ((millimetres - from) / (to - from)).clamp(0.0, 1.0);
    (low + (high - low) * part).round() as u8
}

/// Dry ground shows, clouds are a haze, and rain goes from blue through purple to yellow.
fn ramp() -> Vec<(u8, Rgb, u8)> {
    vec![
        (0, Rgb(0xb8bec8), 0),
        (60, Rgb(0xb8bec8), 70),
        (72, Rgb(0x3f8cff), 140),
        (120, Rgb(0x2b55e0), 180),
        (170, Rgb(0x8b3fd1), 195),
        (215, Rgb(0xd84a8f), 205),
        (255, Rgb(0xffd23a), 230),
    ]
}

/// A moment of the day, by the minutes since midnight.
pub fn time(minutes: u32) -> String {
    let said = clock(minutes / 60 % 24);
    let (hour, half) = said.split_at(said.len() - 3);
    format!("{hour}:{:02}{half}", minutes % 60)
}

/// What the line under the map says on the way: the time it is `now`, in minutes since midnight, then times every 10
/// minutes or so up to the last of so many hours, the first of which is this one.
pub fn times(now: u32, hours: usize) -> Vec<String> {
    const STEPS: usize = 6;
    let base = now / 60 * 60;
    // When each picture is of, the first being how it is now.
    let at = |hour: usize| if hour == 0 { now } else { base + 60 * hour as u32 };
    let between = |step: usize| {
        let (hour, part) = (step / STEPS, (step % STEPS) as u32);
        if part == 0 {
            return at(hour);
        }
        let exact = at(hour) + (at(hour + 1) - at(hour)) * part / STEPS as u32;
        (exact + 5) / 10 * 10
    };
    (0..=hours.saturating_sub(1) * STEPS).map(|step| time(between(step))).collect()
}

/// How an hour of a day is said.
pub fn clock(hour: u32) -> String {
    let half = if hour < 12 { "AM" } else { "PM" };
    let hour = match hour % 12 {
        0 => 12,
        hour => hour,
    };
    format!("{hour} {half}")
}

pub fn read_rain(text: &str) -> Option<Film> {
    let all: Value = json::from_str(text).ok()?;
    let points = all.as_array()?;
    if points.len() != (COLUMNS * ROWS) as usize {
        return None;
    }
    let frames = (0..HOURS)
        .map(|at| {
            let values = points
                .iter()
                .map(|point| {
                    let hourly = &point["hourly"];
                    let rain = hourly["precipitation"][at].as_f64()?;
                    Some(value(rain, hourly["cloud_cover"][at].as_f64().unwrap_or(0.0)))
                })
                .collect::<Option<Vec<_>>>()?;
            let time = points[points.len() / 2]["hourly"]["time"][at].as_str()?;
            let hour = time.get(11..13)?.parse().ok()?;
            let said = if at == 0 { "Now".into() } else { clock(hour) };
            Some((said, values))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Film {
        columns: COLUMNS,
        rows: ROWS,
        frames,
        ramp: ramp(),
        seconds: SECONDS,
        line: Vec::new(),
    })
}
