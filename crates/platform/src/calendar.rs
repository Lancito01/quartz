//! Today's date, and how Windows is set to call the days and months.

use quartz_core::{
    calendar::{Day, Words},
    settings::Show,
};
use windows::Win32::{
    Foundation::SYSTEMTIME,
    Globalization::{
        DATE_LONGDATE, DATE_YEARMONTH, ENUM_DATE_FORMATS_FLAGS, GetDateFormatEx, GetLocaleInfoEx,
        LOCALE_IFIRSTDAYOFWEEK, LOCALE_SDAYNAME1, LOCALE_SNAME, LOCALE_SSHORTESTDAYNAME1,
    },
    System::SystemInformation::GetLocalTime,
};
use windows_core::PCWSTR;

pub fn today() -> Day {
    let now = unsafe { GetLocalTime() };
    Day::new(now.wYear.into(), now.wMonth as u8, now.wDay as u8)
}

/// Read once, as it rarely changes and a calendar doesn't stay open long.
pub struct Region {
    name: String,
    first_day: u8,
    weekdays: [[String; 2]; 7],
    /// As the clock is set.
    pub use24h: Show,
}

fn info(what: u32) -> String {
    let mut buffer = [0; 85];
    let length = unsafe { GetLocaleInfoEx(PCWSTR::null(), what, Some(&mut buffer)) };
    // The length counts the zero at the end.
    String::from_utf16_lossy(&buffer[..length.max(1) as usize - 1])
}

fn format(day: Day, how: ENUM_DATE_FORMATS_FLAGS) -> String {
    let date = SYSTEMTIME {
        wYear: day.year as u16,
        wMonth: day.month.into(),
        wDay: day.day.into(),
        ..Default::default()
    };
    let mut buffer = [0; 80];
    let length = unsafe {
        GetDateFormatEx(
            PCWSTR::null(),
            how,
            Some(&date),
            PCWSTR::null(),
            Some(&mut buffer),
            PCWSTR::null(),
        )
    };
    String::from_utf16_lossy(&buffer[..length.max(1) as usize - 1])
}

impl Region {
    pub fn read(use24h: Show) -> Self {
        // Windows numbers these one after another, from Monday.
        let names =
            |day| [LOCALE_SSHORTESTDAYNAME1, LOCALE_SDAYNAME1].map(|first| info(first + day));
        Self {
            name: info(LOCALE_SNAME),
            first_day: info(LOCALE_IFIRSTDAYOFWEEK).parse().unwrap_or(0),
            weekdays: std::array::from_fn(|day| names(day as u32)),
            use24h,
        }
    }
}

impl Words for Region {
    fn month(&self, day: Day) -> String {
        format(day, DATE_YEARMONTH)
    }

    fn date(&self, day: Day) -> String {
        format(day, DATE_LONGDATE)
    }

    fn time(&self, minutes: u16) -> String {
        crate::clock::time_of(minutes, self.use24h)
    }

    fn weekday(&self, day: u8) -> [String; 2] {
        self.weekdays[usize::from(day % 7)].clone()
    }

    fn first_day(&self) -> u8 {
        self.first_day % 7
    }

    fn region(&self) -> &str {
        &self.name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_names_every_day_and_month() {
        let region = Region::read(Show::Always);
        for day in 0..7 {
            assert!(region.weekday(day).iter().all(|name| !name.is_empty()));
        }
        assert!(
            region.first_day < 7 && region.name.contains('-'),
            "{}",
            region.name
        );
        for day in [
            Day::new(1602, 1, 1),
            Day::new(2028, 2, 29),
            Day::new(9998, 12, 31),
        ] {
            assert!(!region.month(day).is_empty(), "{day:?}");
            assert!(region.date(day).len() > region.month(day).len(), "{day:?}");
        }
        assert!(region.time(9 * 60 + 5).contains("9:05") && region.time(22 * 60).contains("22"));
        assert!(today().year >= 2026);
    }
}
