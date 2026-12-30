//! Events of one's own, made on the calendar and kept with the to-do list. One that repeats is kept once, so changing it
//! changes all of them.

use super::super::events::Entry;
use quartz_widget::Day;
use serde::{Deserialize, Serialize};

const DAY: i64 = 86_400;
/// Letters in a title.
pub const TITLE: usize = 100;
/// The accent of the palette and the seven of the rainbow, by the numbers events keep.
pub const COLORS: [&str; 8] = [
    "Accent", "Red", "Orange", "Yellow", "Green", "Blue", "Indigo", "Violet",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Repeat {
    #[default]
    Never,
    Weekly,
    Monthly,
    Yearly,
}

impl Repeat {
    pub const ALL: [Self; 4] = [Self::Never, Self::Weekly, Self::Monthly, Self::Yearly];

    pub fn name(self) -> &'static str {
        match self {
            Self::Never => "Never",
            Self::Weekly => "Weekly",
            Self::Monthly => "Monthly",
            Self::Yearly => "Yearly",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Own {
    pub id: u64,
    #[serde(default)]
    pub title: String,
    /// The first day it's on, as days since 1970.
    pub day: i64,
    /// Minutes after midnight. Without them it's the whole day.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<u16>,
    #[serde(default)]
    pub repeat: Repeat,
    /// The days of the week a weekly one is on, a bit each from Monday's up. Without any it's that of its first day, as
    /// those saved before there was a choice are.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub days: u8,
    /// Which of `COLORS`.
    #[serde(default)]
    pub color: u8,
}

fn is_zero(days: &u8) -> bool {
    *days == 0
}

impl Own {
    pub fn is_on(&self, day: i64) -> bool {
        if day < self.day {
            return false;
        }
        if self.repeat == Repeat::Never {
            return day == self.day;
        }
        let (first, then) = (Day::from_number(self.day), Day::from_number(day));
        // In a month that's too short for it, it's on the last day.
        let same = then.day == first.day || then.day < first.day && then.plus(1).day == 1;
        match self.repeat {
            Repeat::Weekly if self.days == 0 => (day - self.day) % 7 == 0,
            Repeat::Weekly => self.days & (1 << then.weekday()) != 0,
            Repeat::Monthly => same,
            _ => same && then.month == first.month,
        }
    }

    /// It on one of its days, which it takes an hour of, or all of.
    fn entry(&self, day: i64) -> Entry {
        let midnight = day * DAY;
        let (start, end) = match self.at {
            Some(at) => {
                let start = midnight + i64::from(at) * 60;
                (start, (start + 3600).min(midnight + DAY))
            }
            None => (midnight, midnight + DAY),
        };
        Entry {
            start,
            end,
            whole_day: self.at.is_none(),
            title: self.title.clone(),
            color: self.color,
            own: self.id,
        }
    }
}

/// All there is of these from the first day to the last.
pub fn between(all: &[Own], [first, last]: [Day; 2]) -> Vec<Entry> {
    let days = first.number()..=last.number();
    days.flat_map(|day| {
        let on = all.iter().filter(move |one| one.is_on(day));
        on.map(move |one| one.entry(day))
    })
    .collect()
}

/// A time of the day as typed, like `9`, `930`, `21:05` or `9:30 pm`. Nothing typed is all day, which is `Some(None)`.
pub fn read_time(text: &str) -> Option<Option<u16>> {
    let text = text.trim().to_ascii_lowercase().replace([' ', '.'], ":");
    let text = text.trim_matches(':');
    if text.is_empty() {
        return Some(None);
    }
    let halves = [("a:m", false), ("p:m", true), ("am", false), ("pm", true)];
    let half = halves
        .into_iter()
        .find_map(|(end, after)| Some((text.strip_suffix(end)?.trim_end_matches(':'), after)));
    let text = half.map_or(text, |(rest, _)| rest);
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let (hours, minutes) = match text.split_once(':') {
        Some((hours, minutes)) if minutes.len() == 2 => (hours, minutes),
        Some(_) => return None,
        None if text.len() > 2 && text.is_ascii() => text.split_at(text.len() - 2),
        None => (text, "00"),
    };
    if !digits(hours) || !digits(minutes) || hours.len() > 2 {
        return None;
    }
    let (mut hours, minutes): (u16, u16) = (hours.parse().ok()?, minutes.parse().ok()?);
    if let Some((_, after)) = half {
        if !(1..=12).contains(&hours) {
            return None;
        }
        hours = hours % 12 + if after { 12 } else { 0 };
    }
    (hours < 24 && minutes < 60).then_some(Some(hours * 60 + minutes))
}

