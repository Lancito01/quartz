//! Dates, the weeks as ISO counts them, and how Windows says them, through `Words`.

/// A date, as we count them now also for long ago.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Day {
    pub year: i32,
    /// From 1, like the day.
    pub month: u8,
    pub day: u8,
}

impl Day {
    pub const fn new(year: i32, month: u8, day: u8) -> Self {
        Self { year, month, day }
    }

    /// Like `2026-12-27`.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.trim().splitn(3, '-');
        let mut next = || parts.next()?.parse::<i32>().ok();
        let (year, month, day) = (next()?, next()?, next()?);
        let date = Self::new(year, month.try_into().ok()?, day.try_into().ok()?);
        (Self::from_number(date.number()) == date).then_some(date)
    }

    /// Days since 1970 began.
    pub fn number(self) -> i64 {
        // Years that start in March have their leap day at the end.
        let (month, day) = (i64::from(self.month), i64::from(self.day));
        let year = i64::from(self.year) - i64::from(month <= 2);
        let (era, of_era) = (year.div_euclid(400), year.rem_euclid(400));
        let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
        let days = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
        era * 146_097 + days - 719_468
    }

    pub fn from_number(number: i64) -> Self {
        let number = number + 719_468;
        let (era, of_era) = (number.div_euclid(146_097), number.rem_euclid(146_097));
        let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
        let of_year = of_era - (365 * year + year / 4 - year / 100);
        let from_march = (5 * of_year + 2) / 153;
        let day = of_year - (153 * from_march + 2) / 5 + 1;
        let month = (from_march + 2) % 12 + 1;
        let year = year + era * 400 + i64::from(month <= 2);
        Self::new(year as i32, month as u8, day as u8)
    }

    /// 0 for Monday.
    pub fn weekday(self) -> u8 {
        // 1970 began on a Thursday.
        (self.number() + 3).rem_euclid(7) as u8
    }

    pub fn plus(self, days: i64) -> Self {
        Self::from_number(self.number() + days)
    }

    /// The number of its week: ISO weeks start on Monday and belong to the year that has their Thursday.
    pub fn week(self) -> u32 {
        let thursday = self.plus(3 - i64::from(self.weekday()));
        let first = Self::new(thursday.year, 1, 1);
        ((thursday.number() - first.number()) / 7 + 1) as u32
    }
}

/// How Windows calls things, and where it starts a week.
pub trait Words {
    /// The month a day is in, with its year.
    fn month(&self, day: Day) -> String;
    /// All of a date.
    fn date(&self, day: Day) -> String;
    /// A time of the day, in minutes.
    fn time(&self, minutes: u16) -> String;
    /// The name of a day of the week, with 0 for Monday: in a letter or two, and in full.
    fn weekday(&self, day: u8) -> [String; 2];
    /// 0 for Monday.
    fn first_day(&self) -> u8;
    /// Like `en-US`.
    fn region(&self) -> &str;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_counted_right_over_leap_years() {
        assert_eq!(Day::new(1970, 1, 1).number(), 0);
        assert_eq!(Day::new(2026, 12, 27).weekday(), 6);
        assert_eq!(Day::new(2024, 2, 28).plus(1), Day::new(2024, 2, 29));
        assert_eq!(Day::new(2000, 2, 28).plus(1), Day::new(2000, 2, 29));
        assert_eq!(Day::new(1900, 2, 28).plus(1), Day::new(1900, 3, 1));
        assert_eq!(Day::new(2026, 12, 31).plus(1), Day::new(2027, 1, 1));
        // Every day of four centuries follows the one before.
        let first = Day::new(1900, 1, 1).number();
        let mut last = Day::from_number(first - 1);
        for number in first..first + 146_097 {
            let day = Day::from_number(number);
            assert_eq!(day.number(), number);
            let next_of_month =
                (day.year, day.month, day.day) == (last.year, last.month, last.day + 1);
            assert!(next_of_month || (day.day == 1 && day > last), "{day:?}");
            last = day;
        }
        assert_eq!(Day::parse("2028-02-29"), Some(Day::new(2028, 2, 29)));
        for wrong in ["2027-02-29", "2027-13-01", "2027-1", "today"] {
            assert_eq!(Day::parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn weeks_are_iso_weeks_around_new_year() {
        for (year, month, day, week) in [
            (2020, 12, 31, 53),
            (2021, 1, 3, 53),
            (2021, 1, 4, 1),
            (2024, 12, 29, 52),
            (2024, 12, 30, 1),
            (2026, 1, 1, 1),
            (2026, 12, 28, 53),
            (2027, 1, 3, 53),
            (2027, 1, 4, 1),
        ] {
            let date = Day::new(year, month, day);
            assert_eq!(date.week(), week, "{date:?}");
        }
    }
}
