//! One's own events.

use crate::widgets::clock::code::home::own::*;
use quartz_widget::Day;

const DAY: i64 = 86_400;

fn own(day: Day, repeat: Repeat) -> Own {
    Own {
        id: 1,
        title: "x".into(),
        day: day.number(),
        at: None,
        repeat,
        days: 0,
        color: 0,
    }
}

fn days(one: &Own, from: Day, count: i64) -> Vec<(u8, u8)> {
    let all = (0..count).map(|at| from.plus(at));
    let on = all.filter(|day| one.is_on(day.number()));
    on.map(|day| (day.month, day.day)).collect()
}

#[test]
fn what_repeats_is_on_its_days() {
    let first = Day::new(2027, 1, 31);
    let new_year = Day::new(2027, 1, 1);
    assert_eq!(days(&own(first, Repeat::Never), new_year, 400), [(1, 31)]);
    assert_eq!(
        days(&own(first, Repeat::Weekly), new_year, 46),
        [(1, 31), (2, 7), (2, 14)]
    );
    // A month without a 31st has it on its last day.
    assert_eq!(
        days(&own(first, Repeat::Monthly), new_year, 121),
        [(1, 31), (2, 28), (3, 31), (4, 30)]
    );
    let leap = own(Day::new(2028, 2, 29), Repeat::Yearly);
    assert_eq!(days(&leap, Day::new(2029, 1, 1), 365), [(2, 28)]);
    assert_eq!(days(&leap, Day::new(2032, 1, 1), 366), [(2, 29)]);
    // Nothing before it began.
    assert!(days(&leap, Day::new(2027, 1, 1), 365).is_empty());
}

#[test]
fn times_are_read_as_people_write_them() {
    for (text, minutes) in [
        ("9", 540),
        ("09:05", 545),
        ("930", 570),
        ("2130", 1290),
        ("21.05", 1265),
        ("9pm", 1260),
        ("12 am", 0),
        ("12:30 p.m.", 750),
    ] {
        assert_eq!(read_time(text), Some(Some(minutes)), "{text}");
    }
    assert_eq!(read_time("  "), Some(None));
    for wrong in ["24:00", "9:60", "13pm", "noon", "9:5", "12345", "-3", "é12"] {
        assert_eq!(read_time(wrong), None, "{wrong}");
    }
}

#[test]
fn it_takes_an_hour_within_its_day() {
    let day = Day::new(2027, 1, 5);
    let mut one = own(day, Repeat::Never);
    one.at = Some(23 * 60 + 30);
    let all = between(&[one], [day.plus(-1), day.plus(1)]);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].end, (day.number() + 1) * DAY);
    assert!(all[0].is_on(day) && !all[0].is_on(day.plus(1)));
}
