//! What the flyout shows, asked for only when it's opened: the days and hours ahead, and the rain around the place.

use super::answers::{Place, sky};
use super::forecast::Services;
use super::map;
use quartz_widget::{
    Sky,
    flyout::{Film, Tile},
    json::{self, Value},
    net::{Net, Request},
};

/// How old it can be when the flyout opens without it being asked for again.
pub const FRESH: std::time::Duration = std::time::Duration::from_secs(10 * 60);

#[derive(Clone, Debug, PartialEq)]
pub struct Hour {
    /// Of the day, where the place is.
    pub at: u32,
    pub celsius: f32,
    pub sky: Sky,
    pub day: bool,
    /// The chance of rain or snow, in percent.
    pub chance: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Day {
    /// Like `2026-12-30`.
    pub date: String,
    pub sky: Sky,
    pub chance: u8,
    pub low: f32,
    pub high: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Wind {
    /// In kilometres an hour.
    pub speed: f32,
    pub gusts: f32,
    /// Where it comes from, in degrees from north.
    pub from: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Detail {
    /// How far the place's time is from UTC, in seconds.
    pub offset: i64,
    pub now: Hour,
    pub wind: Wind,
    /// From this hour on.
    pub hours: Vec<Hour>,
    /// From today on.
    pub days: Vec<Day>,
    /// The squares of the map, and the rain over it. Either can be missing.
    pub tiles: Vec<Tile>,
    pub film: Option<Film>,
}

fn path(place: &Place) -> String {
    format!(
        "/v1/forecast?latitude={}&longitude={}&current=temperature_2m,weather_code,is_day,wind_speed_10m,\
         wind_gusts_10m,wind_direction_10m&hourly=temperature_2m,weather_code,is_day,precipitation_probability\
         &daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max\
         &timezone=auto&forecast_days=7&forecast_hours=12",
        super::answers::rounded(place.latitude),
        super::answers::rounded(place.longitude)
    )
}

/// The hour of a time like `2026-12-30T15:00`.
fn hour_of(time: &Value) -> Option<u32> {
    time.as_str()?.get(11..13)?.parse().ok()
}

pub fn read(text: &str) -> Option<Detail> {
    let all: Value = json::from_str(text).ok()?;
    let number = |value: &Value| value.as_f64().map(|one| one as f32);
    let chance = |value: &Value| value.as_f64().unwrap_or(0.0).clamp(0.0, 100.0) as u8;
    let code = |value: &Value| Some(sky(value.as_f64()? as u32));
    let day = |value: &Value| Some(value.as_f64()? != 0.0);
    let now = &all["current"];
    let hourly = &all["hourly"];
    let hours = (0..hourly["time"].as_array()?.len())
        .map(|at| {
            Some(Hour {
                at: hour_of(&hourly["time"][at])?,
                celsius: number(&hourly["temperature_2m"][at])?,
                sky: code(&hourly["weather_code"][at])?,
                day: day(&hourly["is_day"][at])?,
                chance: chance(&hourly["precipitation_probability"][at]),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let daily = &all["daily"];
    let days = (0..daily["time"].as_array()?.len())
        // The furthest may not be known yet.
        .map_while(|at| {
            Some(Day {
                date: daily["time"][at].as_str()?.to_owned(),
                sky: code(&daily["weather_code"][at])?,
                chance: chance(&daily["precipitation_probability_max"][at]),
                low: number(&daily["temperature_2m_min"][at])?,
                high: number(&daily["temperature_2m_max"][at])?,
            })
        })
        .collect();
    Some(Detail {
        offset: all["utc_offset_seconds"].as_i64().unwrap_or(0),
        now: Hour {
            at: hour_of(&now["time"])?,
            celsius: number(&now["temperature_2m"])?,
            sky: code(&now["weather_code"])?,
            day: day(&now["is_day"])?,
            chance: hours.first().map_or(0, |hour| hour.chance),
        },
        wind: Wind {
            speed: number(&now["wind_speed_10m"])?,
            gusts: number(&now["wind_gusts_10m"])?,
            from: number(&now["wind_direction_10m"])?,
        },
        hours,
        days,
        tiles: Vec::new(),
        film: None,
    })
}

fn get(net: &dyn Net, url: String) -> Result<Vec<u8>, String> {
    let answer = net.http(&Request::get(url))?;
    match answer.status {
        200 => Ok(answer.body),
        status => Err(format!("answered {status}")),
    }
}

/// Asks for all of it, and hands it over as soon as the forecast is there, with the map that was `known` of the same
/// place, and again with the map as it is now.
pub fn ask(
    net: &dyn Net,
    services: &Services,
    place: &Place,
    known: Option<Detail>,
    report: impl Fn(Result<Detail, String>),
) {
    let answer = get(net, format!("{}{}", services.forecast, path(place)))
        .and_then(|body| read(&String::from_utf8_lossy(&body)).ok_or_else(|| "the answer makes no sense".into()));
    let mut detail = match answer {
        Ok(detail) => detail,
        Err(why) => return report(Err(why)),
    };
    // Without the old rain the map would lose its clouds and its line until the new one is there.
    (detail.tiles, detail.film) = known.map(|one| (one.tiles, one.film)).unwrap_or_default();
    report(Ok(detail.clone()));
    // The ground doesn't change, so it's asked for once.
    if detail.tiles.is_empty() {
        detail.tiles = map::squares(place)
            .into_iter()
            .filter_map(|(at, path)| Some(Tile { at, png: get(net, format!("{}{path}", services.tiles)).ok()? }))
            .collect();
    }
    let rain = get(net, format!("{}{}", services.forecast, map::rain_path(place)));
    detail.film = rain.ok().and_then(|body| map::read_rain(&String::from_utf8_lossy(&body)));
    report(Ok(detail));
}
