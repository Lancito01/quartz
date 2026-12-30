//! The flyout: now, the hours and days ahead, and a map with the rain to come. Nothing on it is clicked.

use super::{
    answers::{Unit, temperature},
    detail::{Day, Detail},
    map::{self, clock},
};
use quartz_widget::{
    Sky, Symbol,
    color::Rgb,
    flyout::{Ink, Look, Part, Role, Sheet, Tile},
    lay::{self, Column, NEAR, PAD, SMALL, aligned, bold, part, text},
    Rect,
};

/// How many of the hours ahead fit side by side.
const HOURS: usize = 8;

fn words(sky: Sky) -> &'static str {
    match sky {
        Sky::Clear => "Clear",
        Sky::Cloudy => "Cloudy",
        Sky::LightRain => "Light rain",
        Sky::HeavyRain => "Heavy rain",
        Sky::Snow => "Snow",
        Sky::Thunder => "Thunderstorm",
    }
}

/// Whole degrees without the letter.
fn degrees(celsius: f32, unit: Unit) -> String {
    temperature(celsius, unit).trim_end_matches(['C', 'F']).to_owned()
}

/// The point of the compass nearest to where the wind comes from.
pub fn compass(from: f32) -> &'static str {
    const POINTS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
    POINTS[((from.rem_euclid(360.0) / 45.0).round() as usize) % 8]
}

fn speed(kilometres: f32, unit: Unit) -> String {
    match unit {
        Unit::Celsius => format!("{kilometres:.0} km/h"),
        Unit::Fahrenheit => format!("{:.0} mph", kilometres * 0.621_371),
    }
}

/// The day of the week of a date like `2026-12-30`.
pub fn weekday(date: &str) -> &'static str {
    const NAMES: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let mut numbers = date.split('-').map(|one| one.parse::<i64>().unwrap_or(1));
    let [year, month, day] = [(); 3].map(|()| numbers.next().unwrap_or(1));
    // Sakamoto's.
    let shift = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let year = if month < 3 { year - 1 } else { year };
    let month = (month.clamp(1, 12) - 1) as usize;
    let sum = year + year / 4 - year / 100 + year / 400 + shift[month] + day;
    NAMES[sum.rem_euclid(7) as usize]
}

/// The colour of a temperature, from cold blue through green and yellow to red.
pub fn warmth(celsius: f32) -> Rgb {
    const SCALE: [(f32, u32); 7] = [
        (-10.0, 0x5b6ee1),
        (0.0, 0x4aa8e0),
        (10.0, 0x6fd0b0),
        (18.0, 0xd9d24a),
        (24.0, 0xffb02e),
        (30.0, 0xff7a30),
        (38.0, 0xe8453c),
    ];
    let above = SCALE.iter().position(|one| one.0 >= celsius).unwrap_or(SCALE.len() - 1).max(1);
    let ((from, first), (to, last)) = (SCALE[above - 1], SCALE[above]);
    Rgb(first).mix(Rgb(last), ((celsius - from) / (to - from)).clamp(0.0, 1.0))
}

fn symbol(sky: Sky, day: bool) -> Look {
    Look::Symbol {
        symbol: Symbol::Sky(sky, day),
        ink: Ink::Sky,
    }
}

fn said(id: &str, rect: Rect, look: Look, name: String) -> Part {
    Part {
        name,
        role: Role::Text,
        ..part(id, rect, look)
    }
}

fn chance(percent: u8) -> Option<String> {
    (percent >= 10).then(|| format!("{}%", (u32::from(percent) + 2) / 5 * 5))
}

fn now(column: &mut Column, place: &str, detail: &Detail, unit: Unit) {
    let rem = column.rem;
    let tile = column.tile(6.0 * rem, NEAR);
    column.put(part("now tile", tile, Look::Tile { lit: false }));
    let (x, wide) = (tile.x + PAD * rem, tile.width - 2.0 * PAD * rem);
    let line = |top: f32, high: f32| Rect::new(x, tile.y + top * rem, wide, high * rem);
    let here = &detail.now;
    // Coordinates are both of them; of a name the town is enough.
    let numbers = place.starts_with(|first: char| first.is_ascii_digit() || first == '-');
    let name = place.split(',').next().filter(|_| !numbers).unwrap_or(place);
    column.put(said("place", line(0.5, 1.5), bold(name, rem, Ink::Text), place.to_owned()));
    let warm = temperature(here.celsius, unit);
    let left = Rect::new(x, tile.y + 2.0 * rem, 7.0 * rem, 2.6 * rem);
    let look = bold(&degrees(here.celsius, unit), 2.4 * rem, Ink::Text);
    column.put(said("temperature", left, look, warm));
    let sky = words(here.sky);
    column.put(said("sky", line(4.5, 1.2), text(sky, SMALL * rem, Ink::Quiet), sky.into()));
    let big = 3.2 * rem;
    let at = Rect::new((tile.x + tile.width) - PAD * rem - big, tile.y + 0.5 * rem, big, big);
    column.put(part("symbol", at, symbol(here.sky, here.day)));
    if let Some(today) = detail.days.first() {
        let span = format!("H {}  L {}", degrees(today.high, unit), degrees(today.low, unit));
        let look = aligned(text(&span, SMALL * rem, Ink::Text), false, 1.0);
        column.put(said("span", line(3.6, 1.1), look, span.clone()));
    }
    let wind = &detail.wind;
    let wind = format!(
        "Wind {} {}, gusts {}",
        speed(wind.speed, unit),
        compass(wind.from),
        speed(wind.gusts, unit)
    );
    let look = aligned(text(&wind, SMALL * rem, Ink::Quiet), false, 1.0);
    column.put(said("wind", line(4.6, 1.1), look, wind.clone()));
}

fn hours(column: &mut Column, detail: &Detail, unit: Unit) {
    let rem = column.rem;
    let tile = column.tile(6.0 * rem, NEAR);
    column.put(part("hours tile", tile, Look::Tile { lit: false }));
    let wide = (tile.width - PAD * rem) / HOURS as f32;
    for (at, hour) in detail.hours.iter().take(HOURS).enumerate() {
        let x = tile.x + PAD * rem / 2.0 + wide * at as f32;
        let line = |top: f32, high: f32| Rect::new(x, tile.y + top * rem, wide, high * rem);
        let middle = |words: &str, strong: bool, ink: Ink| aligned(text(words, SMALL * rem, ink), strong, 0.5);
        let time = if at == 0 { "Now".to_owned() } else { clock(hour.at) };
        let warm = temperature(hour.celsius, unit);
        let name = format!("{time}: {warm}, {}", words(hour.sky));
        // Smaller and closed up, so that one hour doesn't run into the next.
        let short = time.replace(' ', "");
        let over = aligned(text(&short, 0.74 * rem, Ink::Quiet), true, 0.5);
        column.put(said(&format!("hour {at}"), line(0.4, 1.2), over, name));
        // With rain to speak of the sky is smaller and higher, and the chance is part of it; else it's in the middle.
        let rain = chance(hour.chance);
        let (side, top) = if rain.is_some() { (1.5, 1.75) } else { (1.75, 2.1) };
        let under = Rect::new(x + (wide - side * rem) / 2.0, tile.y + top * rem, side * rem, side * rem);
        column.put(part(&format!("hour {at} sky"), under, symbol(hour.sky, hour.day)));
        if let Some(chance) = rain {
            let look = aligned(text(&chance, 0.7 * rem, Ink::Accent), true, 0.5);
            column.put(part(&format!("hour {at} chance"), line(3.3, 0.9), look));
        }
        let look = middle(&degrees(hour.celsius, unit), true, Ink::Text);
        column.put(part(&format!("hour {at} temperature"), line(4.5, 1.2), look));
    }
}

fn days(column: &mut Column, days: &[Day], now: f32, unit: Unit) {
    const ROW: f32 = 1.8;
    let rem = column.rem;
    let tile = column.tile((ROW * days.len() as f32 + 0.7) * rem, NEAR);
    column.put(part("days tile", tile, Look::Tile { lit: false }));
    // One scale for all of them.
    let lowest = days.iter().map(|day| day.low).fold(f32::MAX, f32::min);
    let highest = days.iter().map(|day| day.high).fold(f32::MIN, f32::max);
    let span = (highest - lowest).max(1.0);
    let x = tile.x + PAD * rem;
    for (at, day) in days.iter().enumerate() {
        let top = tile.y + (0.35 + ROW * at as f32) * rem;
        let cell = |from: f32, wide: f32| Rect::new(x + from * rem, top, wide * rem, ROW * rem);
        let id = |part: &str| format!("day {at} {part}");
        let title = if at == 0 { "Today" } else { weekday(&day.date) };
        let (low, high) = (temperature(day.low, unit), temperature(day.high, unit));
        let name = format!("{title}: {}, {low} to {high}", words(day.sky));
        column.put(said(&id("name"), cell(0.0, 3.4), bold(title, SMALL * rem, Ink::Text), name));
        let rain = chance(day.chance);
        let (side, down) = if rain.is_some() { (1.1, 0.08) } else { (1.35, (ROW - 1.35) / 2.0) };
        // All of them about one middle.
        let under = Rect::new(x + (4.4 - side / 2.0) * rem, top + down * rem, side * rem, side * rem);
        column.put(part(&id("sky"), under, symbol(day.sky, true)));
        if let Some(chance) = rain {
            let look = aligned(text(&chance, 0.62 * rem, Ink::Accent), true, 0.5);
            column.put(part(&id("chance"), Rect::new(x + 3.3 * rem, top + 1.12 * rem, 2.2 * rem, 0.66 * rem), look));
        }
        let right = |words: &str, ink| aligned(text(words, SMALL * rem, ink), false, 1.0);
        column.put(part(&id("low"), cell(5.6, 2.2), right(&degrees(day.low, unit), Ink::Quiet)));
        let end = (tile.x + tile.width) - PAD * rem;
        column.put(part(&id("high"), Rect::new(end - 2.4 * rem, top, 2.4 * rem, ROW * rem), right(&degrees(day.high, unit), Ink::Text)));
        let from = x + 8.5 * rem;
        let high_bar = 0.43 * rem;
        let rail = Rect::new(from, top + (ROW * rem - high_bar) / 2.0, end - 3.1 * rem - from, high_bar);
        let share = |celsius: f32| ((celsius - lowest) / span).clamp(0.0, 1.0);
        let stops = (0..5).map(|step| warmth(day.low + (day.high - day.low) * step as f32 / 4.0)).collect();
        let look = Look::Range {
            from: share(day.low),
            to: share(day.high),
            stops,
            dot: (at == 0).then(|| share(now)),
        };
        column.put(part(&id("range"), rail, look));
    }
}

fn map(column: &mut Column, detail: &Detail, unit: Unit, since: i64) {
    let rem = column.rem;
    // The map comes after the forecast.
    if detail.tiles.is_empty() && detail.film.is_none() {
        return map_waiting(column, map_height(column));
    }
    let wide = column.sheet.width - 2.0 * lay::AROUND * rem;
    let scale = wide / map::WIDE as f32;
    let tile = column.tile((map::HIGH as f32 * scale).round(), NEAR);
    let images = detail
        .tiles
        .iter()
        .map(|one| Tile {
            at: Rect::new(one.at.x * scale, one.at.y * scale, one.at.width * scale, one.at.height * scale),
            png: one.png.clone(),
        })
        .collect();
    column.put(said("map", tile, Look::Tiles { images, dim: true }, "Map of the rain to come".into()));
    if let Some(film) = &detail.film {
        let mut film = film.clone();
        // From the time it is there now to the last hour of the film.
        let minutes = ((since + detail.offset).rem_euclid(24 * 60 * 60) / 60) as u32;
        film.line = map::times(minutes, film.frames.len());
        column.put(part("rain", tile, Look::Film(Box::new(film))));
    }
    let (x, y) = (tile.x + tile.width / 2.0, tile.y + tile.height / 2.0);
    let side = 2.4 * rem;
    let bubble = Rect::new(x - side / 2.0, y - side / 2.0, side, side);
    let look = Look::Mark {
        text: degrees(detail.now.celsius, unit),
        size: rem,
    };
    column.put(part("bubble", bubble, look));
    let under = Rect::new(tile.x, bubble.bottom(), tile.width, 1.2 * rem);
    let look = aligned(text("My location", SMALL * rem, Ink::Text), true, 0.5);
    column.put(part("my location", under, look));
    // As both of them ask. At the top: the timeline has the bottom.
    let credit = "© OpenStreetMap contributors · Open-Meteo";
    let foot = Rect::new(tile.x, tile.y + 0.25 * rem, tile.width - 0.6 * rem, 1.1 * rem);
    let look = aligned(text(credit, 0.66 * rem, Ink::Text), false, 1.0);
    column.put(said("credit", foot, look, credit.into()));
}

/// What's on the way, in the shape of what's to come, so that nothing jumps when it's there.
fn waiting(column: &mut Column) {
    let rem = column.rem;
    let bone = |column: &mut Column, id: String, x: f32, y: f32, wide: f32, high: f32| {
        column.put(part(&id, Rect::new(x, y, wide * rem, high * rem), Look::Skeleton));
    };
    let tile = column.tile(6.0 * rem, NEAR);
    column.put(said("now tile", tile, Look::Tile { lit: false }, "Looking it up".into()));
    let x = tile.x + PAD * rem;
    let end = tile.x + tile.width - PAD * rem;
    bone(column, "bone place".into(), x, tile.y + 0.7 * rem, 7.0, 1.0);
    bone(column, "bone temperature".into(), x, tile.y + 2.2 * rem, 4.5, 2.1);
    bone(column, "bone sky".into(), x, tile.y + 4.7 * rem, 4.0, 0.8);
    bone(column, "bone symbol".into(), end - 3.0 * rem, tile.y + 0.7 * rem, 3.0, 3.0);
    bone(column, "bone wind".into(), end - 11.0 * rem, tile.y + 4.7 * rem, 11.0, 0.8);
    let tile = column.tile(6.0 * rem, NEAR);
    column.put(part("hours tile", tile, Look::Tile { lit: false }));
    let each = (tile.width - PAD * rem) / 8.0;
    for at in 0..8 {
        let middle = tile.x + PAD * rem / 2.0 + each * (at as f32 + 0.5);
        for (row, (top, wide, high)) in [(0.6, 1.8, 0.8), (2.0, 1.5, 1.5), (4.6, 1.5, 0.8)].into_iter().enumerate() {
            bone(column, format!("bone hour {at} {row}"), middle - wide * rem / 2.0, tile.y + top * rem, wide, high);
        }
    }
    let tile = column.tile((1.8 * 7.0 + 0.7) * rem, NEAR);
    column.put(part("days tile", tile, Look::Tile { lit: false }));
    for at in 0..7 {
        let y = tile.y + (0.8 + 1.8 * at as f32) * rem;
        bone(column, format!("bone day {at}"), tile.x + PAD * rem, y, 2.8, 0.9);
        let wide = tile.width / rem - 2.0 * PAD - 4.5;
        bone(column, format!("bone range {at}"), tile.x + (PAD + 4.5) * rem, y, wide, 0.9);
    }
    map_waiting(column, map_height(column));
}

fn map_height(column: &Column) -> f32 {
    let wide = column.sheet.width - 2.0 * lay::AROUND * column.rem;
    (map::HIGH as f32 * wide / map::WIDE as f32).round()
}

fn map_waiting(column: &mut Column, height: f32) {
    let tile = column.tile(height, NEAR);
    column.put(part("map skeleton", tile, Look::Skeleton));
}

/// `since` is when it was opened, in seconds since 1970.
pub fn sheet(place: &str, detail: Option<&Result<Detail, String>>, unit: Unit, since: i64, rem: f32) -> Sheet {
    let mut column = Column::new(rem);
    match detail {
        Some(Ok(detail)) => {
            now(&mut column, place, detail, unit);
            hours(&mut column, detail, unit);
            days(&mut column, &detail.days, detail.now.celsius, unit);
            map(&mut column, detail, unit, since);
        }
        None => waiting(&mut column),
        Some(Err(_)) => {
            let tile = column.tile(3.0 * rem, NEAR);
            column.put(part("none tile", tile, Look::Tile { lit: false }));
            let why = "The forecast can't be had right now";
            let look = aligned(text(why, SMALL * rem, Ink::Quiet), false, 0.5);
            column.put(said("none", tile, look, why.into()));
        }
    }
    column.end()
}
