use quartz_core::{calendar::Day, clock::pattern, settings::Show};
use std::{
    sync::{Mutex, PoisonError},
    time::Duration,
};
use windows::Win32::{
    Foundation::{FILETIME, SYSTEMTIME},
    Globalization::{
        DATE_SHORTDATE, ENUM_DATE_FORMATS_FLAGS, GetDateFormatEx, GetLocaleInfoEx, GetTimeFormatEx,
        LOCALE_SSHORTTIME, LOCALE_STIMEFORMAT, TIME_FORMAT_FLAGS,
    },
    System::{
        SystemInformation::{GetLocalTime, GetSystemTimeAsFileTime, GetTickCount64},
        Time::{
            FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime,
            TzSpecificLocalTimeToSystemTime,
        },
    },
};
use windows_core::{HSTRING, PCWSTR};

const DAYS: [&str; 7] = ["Sun.", "Mon.", "Tue.", "Wed.", "Thu.", "Fri.", "Sat."];

/// The time, as Windows is set to write it or with other hours, like `11:40 PM`, and the date, like `Sat. 12/26/2026`.
pub fn text(seconds: bool, use24h: Show) -> [String; 2] {
    let now = unsafe { GetLocalTime() };
    let day = DAYS[usize::from(now.wDayOfWeek) % 7];
    [time(&now, seconds, use24h), format!("{day} {}", date(&now))]
}

/// A time of the day in minutes, as Windows is set to write it or with other hours.
pub fn time_of(minutes: u16, use24h: Show) -> String {
    let at = SYSTEMTIME {
        wYear: 2000,
        wMonth: 1,
        wDay: 1,
        wHour: minutes / 60 % 24,
        wMinute: minutes % 60,
        ..Default::default()
    };
    time(&at, false, use24h)
}

/// What the clock here shows at a moment in UTC, both in seconds since 1970.
pub fn here(utc: i64) -> i64 {
    let shown = || {
        let ticks = utc.checked_add(11_644_473_600)?.checked_mul(10_000_000)?;
        let file = |ticks: i64| FILETIME {
            dwLowDateTime: ticks as u32,
            dwHighDateTime: (ticks >> 32) as u32,
        };
        let (mut all, mut here) = (SYSTEMTIME::default(), SYSTEMTIME::default());
        unsafe {
            FileTimeToSystemTime(&file(ticks), &mut all).ok()?;
            SystemTimeToTzSpecificLocalTime(None, &all, &mut here).ok()?;
        }
        let day = Day::new(here.wYear.into(), here.wMonth as u8, here.wDay as u8).number();
        let [hour, minute, second] = [here.wHour, here.wMinute, here.wSecond].map(i64::from);
        Some(day * 86_400 + hour * 3600 + minute * 60 + second)
    };
    shown().unwrap_or(utc)
}

fn time(at: &SYSTEMTIME, seconds: bool, use24h: Show) -> String {
    let usual = if seconds {
        LOCALE_STIMEFORMAT
    } else {
        LOCALE_SSHORTTIME
    };
    let usual = format(|buffer| unsafe { GetLocaleInfoEx(PCWSTR::null(), usual, Some(buffer)) });
    let pattern = HSTRING::from(pattern(&usual, use24h));
    format(|buffer| unsafe {
        GetTimeFormatEx(
            PCWSTR::null(),
            TIME_FORMAT_FLAGS(0),
            Some(at),
            &pattern,
            Some(buffer),
        )
    })
}

fn date(at: &SYSTEMTIME) -> String {
    format(|buffer| unsafe {
        GetDateFormatEx(
            PCWSTR::null(),
            ENUM_DATE_FORMATS_FLAGS(DATE_SHORTDATE.0),
            Some(at),
            PCWSTR::null(),
            Some(buffer),
            PCWSTR::null(),
        )
    })
}

static HOURS: Mutex<Show> = Mutex::new(Show::Auto);

/// How `said` writes the time, which is as the clock of the bar is set.
pub fn set_hours(use24h: Show) {
    *HOURS.lock().unwrap_or_else(PoisonError::into_inner) = use24h;
}

/// `moment` for whoever doesn't have the settings.
pub fn said(at: i64) -> String {
    let use24h = *HOURS.lock().unwrap_or_else(PoisonError::into_inner);
    moment(at, use24h)
}

/// A moment in seconds since 1970 as it's said in a sentence, by the clock here at that time: `at 6:40 PM` if it's today,
/// `Sat. at 6:40 PM` if it's in the days around it, and only the date if it's further away.
pub fn moment(at: i64, use24h: Show) -> String {
    let local = |ticks: i64| {
        let file = FILETIME {
            dwLowDateTime: ticks as u32,
            dwHighDateTime: (ticks >> 32) as u32,
        };
        let (mut all, mut here) = (SYSTEMTIME::default(), SYSTEMTIME::default());
        unsafe {
            FileTimeToSystemTime(&file, &mut all).ok()?;
            SystemTimeToTzSpecificLocalTime(None, &all, &mut here).ok()?;
        }
        let day = Day::new(here.wYear.into(), here.wMonth as u8, here.wDay as u8);
        Some((here, day.number()))
    };
    // Windows counts from 1601, in tenths of a millionth.
    let there = at
        .checked_add(11_644_473_600)
        .and_then(|at| at.checked_mul(10_000_000))
        .and_then(local);
    let (Some((there, day)), Some((_, today))) = (there, local(ticks())) else {
        return "some day".into();
    };
    let name = DAYS[usize::from(there.wDayOfWeek) % 7];
    match (day - today).abs() {
        0 => format!("at {}", time(&there, false, use24h)),
        // As a day a week away has the same name.
        1..=6 => format!("{name} at {}", time(&there, false, use24h)),
        _ => date(&there),
    }
}

/// Both of them.
pub fn stamp() -> String {
    text(true, Show::Auto).join(" - ")
}

/// The time now, as Windows counts it.
pub fn ticks() -> i64 {
    let now = unsafe { GetSystemTimeAsFileTime() };
    (i64::from(now.dwHighDateTime) << 32) | i64::from(now.dwLowDateTime)
}

fn format(write: impl Fn(&mut [u16]) -> i32) -> String {
    let mut buffer = [0; 80];
    // The length counts the zero at the end.
    let length = write(&mut buffer).max(1) as usize - 1;
    String::from_utf16_lossy(&buffer[..length])
}

/// The time now in milliseconds since 1970, by UTC.
pub fn unix_ms() -> i64 {
    since_1970(ticks())
}

fn since_1970(ticks: i64) -> i64 {
    (ticks - 116_444_736_000_000_000) / 10_000
}

/// How long this PC is on in milliseconds, also asleep, which no one can set.
pub fn uptime() -> i64 {
    unsafe { GetTickCount64() as i64 }
}

/// Today here as days since 1970, and when it began as `unix_ms` says it.
pub fn today() -> (i64, i64) {
    let now = unsafe { GetLocalTime() };
    let start = SYSTEMTIME {
        wHour: 0,
        wMinute: 0,
        wSecond: 0,
        wMilliseconds: 0,
        ..now
    };
    let (mut all, mut file) = (SYSTEMTIME::default(), FILETIME::default());
    let start = unsafe {
        TzSpecificLocalTimeToSystemTime(None, &start, &mut all)
            .and_then(|()| SystemTimeToFileTime(&all, &mut file))
            .map(|()| (i64::from(file.dwHighDateTime) << 32) | i64::from(file.dwLowDateTime))
    };
    let day = Day::new(now.wYear.into(), now.wMonth as u8, now.wDay as u8).number();
    let day = i64::from(day);
    // Without an answer it's as it would be at UTC.
    (day, start.map_or(day * 86_400_000, since_1970))
}

/// How long until the text changes, and a little more, so as not to wake up just before.
pub fn until_next(seconds: bool) -> Duration {
    remaining(&unsafe { GetLocalTime() }, seconds)
}

fn remaining(now: &SYSTEMTIME, seconds: bool) -> Duration {
    let gone = u64::from(now.wMilliseconds)
        + if seconds {
            0
        } else {
            u64::from(now.wSecond) * 1000
        };
    let all = if seconds { 1000 } else { 60_000 };
    Duration::from_millis(all - gone.min(all) + 5)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wakes_just_after_the_change() {
        let now = SYSTEMTIME {
            wSecond: 58,
            wMilliseconds: 250,
            ..Default::default()
        };
        assert_eq!(remaining(&now, false), Duration::from_millis(1755));
        assert_eq!(remaining(&now, true), Duration::from_millis(755));
    }

    #[test]
    fn has_the_time_and_the_day() {
        let [time, date] = text(false, Show::Auto);
        assert!(DAYS.iter().any(|day| date.starts_with(day)), "{date}");
        assert!(text(true, Show::Auto)[0].len() > time.len());
        // Without the letters for the half of the day.
        let [time, _] = text(false, Show::Always);
        assert!(
            !time.contains(char::is_alphabetic) && time.len() >= 4,
            "{time}"
        );
        assert!(text(false, Show::Never)[0].contains(char::is_whitespace));
    }

    #[test]
    fn today_began_at_midnight() {
        let since = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as i64;
        assert!((unix_ms() - since).abs() < 2000);
        let (day, start) = today();
        // Up to an hour more or less on the days the clocks change.
        assert!((0..90_000_000).contains(&(unix_ms() - start)));
        assert!((start - day * 86_400_000).abs() <= 15 * 3_600_000);
        let now = unsafe { GetLocalTime() };
        assert_eq!(
            day as i64,
            Day::new(now.wYear.into(), now.wMonth as u8, now.wDay as u8).number() as i64
        );
    }

    #[test]
    fn a_moment_is_said_by_how_far_away_it_is() {
        const DAY: i64 = 86_400;
        let now = ticks() / 10_000_000 - 11_644_473_600;
        let of = |at| moment(at, Show::Always);
        assert_eq!(of(now), format!("at {}", text(false, Show::Always)[0]));
        for day in [3, -3] {
            let said = of(now + day * DAY);
            assert!(
                DAYS.iter()
                    .any(|name| said.starts_with(&format!("{name} at "))),
                "{said}"
            );
        }
        assert!(!of(now + 30 * DAY).contains("at "));
        assert_eq!([of(i64::MAX), of(i64::MIN)], ["some day"; 2]);
    }
}
