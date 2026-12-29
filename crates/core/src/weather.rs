//! What the weather services are asked, and what their answers mean.

use crate::settings::TemperatureUnit;
use serde_json::Value;
use std::time::Duration;

/// How often the weather is asked for while something shows it.
pub const EVERY: Duration = Duration::from_secs(15 * 60);
/// From when on it says nothing about now.
pub const OLD: Duration = Duration::from_secs(2 * 60 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sky {
    Clear,
    Cloudy,
    LightRain,
    HeavyRain,
    Snow,
    Thunder,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub celsius: f32,
    pub sky: Sky,
    pub day: bool,
}

/// Where to look for the weather.
#[derive(Clone, Debug, PartialEq)]
pub enum Whereabouts {
    /// As someone wrote it, like `Berlin` or `Portland, Maine`.
    Named(String),
    At(f64, f64),
    /// Where the address of this PC on the internet seems to be.
    ByAddress,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
}

impl Whereabouts {
    /// None unless a place is set, or finding it is allowed.
    pub fn of(place: &str, by_address: bool) -> Option<Self> {
        let place = place.trim();
        match coordinates(place) {
            Some((latitude, longitude)) => Some(Self::At(latitude, longitude)),
            None if !place.is_empty() => Some(Self::Named(place.into())),
            None => by_address.then_some(Self::ByAddress),
        }
    }
}

/// `52.52, 13.41`, if that's what it is.
fn coordinates(text: &str) -> Option<(f64, f64)> {
    let (latitude, longitude) = text.split_once(',')?;
    let number = |text: &str, most: f64| {
        let number = text.trim().parse::<f64>().ok()?;
        (number.abs() <= most).then_some(number)
    };
    Some((number(latitude, 90.0)?, number(longitude, 180.0)?))
}

/// No more than about a kilometre of where someone is has to leave the PC.
fn rounded(degrees: f64) -> f64 {
    // Without a minus before a zero.
    (degrees * 100.0).round() / 100.0 + 0.0
}

/// What to ask Open-Meteo for the weather there. Always in Celsius, so that another unit needs no new answer.
pub fn forecast_path(place: &Place) -> String {
    format!(
        "/v1/forecast?latitude={}&longitude={}&current=temperature_2m,weather_code,is_day",
        rounded(place.latitude),
        rounded(place.longitude)
    )
}

/// What to ask its search for a place, by what's before the first comma.
pub fn search_path(place: &str) -> String {
    let name = place.split(',').next().unwrap_or_default().trim();
    let mut path = "/v1/search?count=20&language=en&format=json&name=".to_owned();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            path.push(byte.into());
        } else {
            path += &format!("%{byte:02X}");
        }
    }
    path
}

pub fn read_forecast(text: &str) -> Option<Reading> {
    let all: Value = serde_json::from_str(text).ok()?;
    let now = &all["current"];
    Some(Reading {
        celsius: now["temperature_2m"].as_f64()? as f32,
        sky: sky(now["weather_code"].as_f64()? as u32),
        day: now["is_day"].as_f64()? != 0.0,
    })
}

/// The best place of an answer for what someone wrote. What's after a comma has to be its country or region.
pub fn read_search(text: &str, wanted: &str) -> Option<Place> {
    let all: Value = serde_json::from_str(text).ok()?;
    let mut rest = wanted
        .split(',')
        .skip(1)
        .map(|part| part.trim().to_lowercase());
    let parts: Vec<String> = rest.by_ref().filter(|part| !part.is_empty()).collect();
    let part = |place: &Value, key: &str| place[key].as_str().unwrap_or_default().to_owned();
    let place = all["results"].as_array()?.iter().find(|place| {
        parts.iter().all(|wanted| {
            part(place, "country_code").to_lowercase() == *wanted
                || ["country", "admin1", "admin2"]
                    .iter()
                    .any(|key| part(place, key).to_lowercase().starts_with(wanted))
        })
    })?;
    // The region tells places of one name in one country apart.
    let mut name = part(place, "name");
    for key in ["admin1", "country"] {
        let more = part(place, key);
        if !more.is_empty() && !name.ends_with(&more) {
            name += &format!(", {more}");
        }
    }
    Some(Place {
        name,
        latitude: place["latitude"].as_f64()?,
        longitude: place["longitude"].as_f64()?,
    })
}

/// Where geojs.io thinks an address is. It gives numbers as text.
pub fn read_address(text: &str) -> Option<Place> {
    let all: Value = serde_json::from_str(text).ok()?;
    let number = |key: &str| {
        all[key]
            .as_f64()
            .or_else(|| all[key].as_str()?.parse().ok())
    };
    let names: Vec<&str> = ["city", "country"]
        .iter()
        .filter_map(|key| all[*key].as_str().filter(|name| !name.is_empty()))
        .collect();
    Some(Place {
        name: names.join(", "),
        latitude: number("latitude")?,
        longitude: number("longitude")?,
    })
}

/// From the codes of the WMO.
fn sky(code: u32) -> Sky {
    match code {
        0 | 1 => Sky::Clear,
        51..=57 | 61 | 66 | 80 => Sky::LightRain,
        63 | 65 | 67 | 81 | 82 => Sky::HeavyRain,
        71..=77 | 85 | 86 => Sky::Snow,
        95.. => Sky::Thunder,
        _ => Sky::Cloudy,
    }
}

pub fn temperature(celsius: f32, unit: TemperatureUnit) -> String {
    let (degrees, sign) = match unit {
        TemperatureUnit::Celsius => (celsius, "°C"),
        TemperatureUnit::Fahrenheit => (celsius * 1.8 + 32.0, "°F"),
    };
    // Without a minus before a zero.
    format!("{:.0}{sign}", degrees.round() + 0.0)
}

/// How long to wait after this many failures in a row. Someone may just be offline for a moment.
pub fn wait(failures: u32) -> Duration {
    match failures {
        0 => EVERY,
        _ => (Duration::from_secs(60) * 2u32.saturating_pow(failures - 1)).min(EVERY),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_asked_until_someone_wants_it() {
        assert_eq!(Whereabouts::of("  ", false), None);
        assert_eq!(Whereabouts::of("", true), Some(Whereabouts::ByAddress));
        // What's set counts, whether finding it is allowed or not.
        let named = Some(Whereabouts::Named("Oslo".into()));
        assert_eq!(Whereabouts::of(" Oslo ", true), named);
        assert_eq!(
            Whereabouts::of("52.52, -13.4", false),
            Some(Whereabouts::At(52.52, -13.4))
        );
        for text in ["91, 0", "Portland, Maine", "5, x", "NaN, 1"] {
            assert_eq!(
                Whereabouts::of(text, false),
                Some(Whereabouts::Named(text.into()))
            );
        }
    }

    #[test]
    fn only_rounded_coordinates_leave() {
        let place = |latitude, longitude| Place {
            name: "Home".into(),
            latitude,
            longitude,
        };
        assert_eq!(
            forecast_path(&place(52.523_456_7, -0.001)),
            "/v1/forecast?latitude=52.52&longitude=0&current=temperature_2m,weather_code,is_day"
        );
        assert!(search_path("São Paulo, Brazil").ends_with("&name=S%C3%A3o%20Paulo"));
        assert!(search_path("a&b=c#d").ends_with("&name=a%26b%3Dc%23d"));
    }

    #[test]
    fn reads_the_weather() {
        let read = |text: &str| read_forecast(text);
        let good = r#"{"latitude":52.5,"current":{"time":"2026-12-27T03:00","interval":900,"temperature_2m":-2.4,"weather_code":73,"is_day":0}}"#;
        let snow = Reading {
            celsius: -2.4,
            sky: Sky::Snow,
            day: false,
        };
        assert_eq!(read(good), Some(snow));
        for bad in [
            "",
            "{}",
            r#"{"error":true,"reason":"x"}"#,
            r#"{"current":{"temperature_2m":null,"weather_code":1,"is_day":1}}"#,
        ] {
            assert_eq!(read(bad), None);
        }
        let all = [0, 2, 45, 55, 65, 77, 82, 86, 96].map(sky);
        use Sky::*;
        assert_eq!(
            all,
            [
                Clear, Cloudy, Cloudy, LightRain, HeavyRain, Snow, HeavyRain, Snow, Thunder
            ]
        );
    }

    #[test]
    fn picks_the_place_that_was_meant() {
        let text = r#"{"results":[
            {"name":"Portland","latitude":45.5,"longitude":-122.7,"country":"United States","country_code":"US","admin1":"Oregon"},
            {"name":"Portland","latitude":43.7,"longitude":-70.3,"country":"United States","country_code":"US","admin1":"Maine"},
            {"name":"Portland","latitude":-38.3,"longitude":141.6,"country":"Australia","country_code":"AU","admin1":"Victoria"}]}"#;
        let find = |wanted: &str| read_search(text, wanted).map(|place| place.name);
        assert_eq!(find("Portland").unwrap(), "Portland, Oregon, United States");
        assert_eq!(
            find("portland, maine").unwrap(),
            "Portland, Maine, United States"
        );
        assert_eq!(
            find("Portland, au").unwrap(),
            "Portland, Victoria, Australia"
        );
        assert_eq!(
            find("Portland, Maine, US").unwrap(),
            "Portland, Maine, United States"
        );
        assert_eq!(
            find("Portland,").unwrap(),
            "Portland, Oregon, United States"
        );
        // Better none than the wrong one.
        assert_eq!(find("Portland, France"), None);
        assert_eq!(read_search(r#"{"generationtime_ms":0.5}"#, "x"), None);
        let city = r#"{"results":[{"name":"Singapore","latitude":1.3,"longitude":103.9,"country":"Singapore"}]}"#;
        assert_eq!(read_search(city, "singapore").unwrap().name, "Singapore");
    }

    #[test]
    fn reads_where_an_address_is() {
        let place = read_address(
            r#"{"latitude":"59.9127","longitude":"10.7461","city":"Oslo","country":"Norway"}"#,
        );
        let place = place.unwrap();
        assert_eq!(
            (place.name.as_str(), place.latitude),
            ("Oslo, Norway", 59.9127)
        );
        // It doesn't know the city of every address, and of some nothing at all.
        let country = r#"{"latitude":"47.0","longitude":"8.0","country":"Switzerland"}"#;
        assert_eq!(read_address(country).unwrap().name, "Switzerland");
        assert_eq!(
            read_address(r#"{"latitude":"nil","longitude":"nil"}"#),
            None
        );
    }

    #[test]
    fn writes_whole_degrees() {
        use TemperatureUnit::*;
        assert_eq!(temperature(21.5, Celsius), "22°C");
        assert_eq!(temperature(-0.4, Celsius), "0°C");
        assert_eq!(temperature(-40.0, Fahrenheit), "-40°F");
        assert_eq!(temperature(20.0, Fahrenheit), "68°F");
    }

    #[test]
    fn waits_longer_after_each_failure() {
        let minutes: Vec<_> = (0..7).map(|n| wait(n).as_secs() / 60).collect();
        assert_eq!(minutes, [15, 1, 2, 4, 8, 15, 15]);
        assert_eq!(wait(u32::MAX), EVERY);
    }
}
