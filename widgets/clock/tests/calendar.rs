//! The calendar and its editor.

use crate::widgets::clock::code::{calendar::*, does::Does, events::*};
use quartz_widget::{Day, flyout::*, private::calendar::Words};

struct Plain(u8);

impl Words for Plain {
    fn month(&self, day: Day) -> String {
        format!("{}-{:02}", day.year, day.month)
    }
    fn date(&self, day: Day) -> String {
        format!("{}-{:02}-{:02}", day.year, day.month, day.day)
    }
    fn time(&self, minutes: u16) -> String {
        format!("{}:{:02}", minutes / 60, minutes % 60)
    }
    fn weekday(&self, day: u8) -> [String; 2] {
        [day.to_string(), format!("day {day}")]
    }
    fn first_day(&self) -> u8 {
        self.0
    }
    fn region(&self) -> &str {
        "en-US"
    }
}

const STYLE: Style = Style {
    rem: 14.0,
    first_day: FirstDay::Auto,
    week_numbers: true,
};

fn said(sheet: &Sheet, id: &str) -> String {
    match &sheet.find(id).unwrap_or_else(|| panic!("no {id}")).look {
        Look::Text { text, .. } | Look::Mark { text, .. } => text.clone(),
        other => panic!("{id}: {other:?}"),
    }
}

fn row(sheet: &Sheet, week: usize) -> Vec<String> {
    let days = (0..7).map(|at| said(sheet, &format!("day {}", 7 * week + at)));
    days.collect()
}

fn weeks(sheet: &Sheet) -> Vec<String> {
    (0..6).map(|n| said(sheet, &format!("week {n}"))).collect()
}

#[test]
fn a_month_has_six_weeks_from_the_first_day_of_a_week() {
    let today = Day::new(2026, 12, 27);
    let sheet = Calendar::default().sheet(STYLE, today, &Plain(0), None);
    // It starts on a Tuesday, and needs five of the six.
    assert_eq!(row(&sheet, 0), ["30", "1", "2", "3", "4", "5", "6"]);
    assert_eq!(row(&sheet, 4), ["28", "29", "30", "31", "1", "2", "3"]);
    assert_eq!(row(&sheet, 5), ["4", "5", "6", "7", "8", "9", "10"]);
    assert_eq!(weeks(&sheet), ["49", "50", "51", "52", "53", "1"]);
    assert!(matches!(
        sheet.find("day 27").unwrap().look,
        Look::Mark { .. }
    ));
    assert_eq!(sheet.find("day 27").unwrap().name, "2026-12-27, today");
    assert_eq!(said(&sheet, "weekday 0"), "0");
    // From Sunday, the weeks are those of the Thursdays in the rows.
    let sunday = Style {
        first_day: FirstDay::Sunday,
        ..STYLE
    };
    let sheet = Calendar::default().sheet(sunday, today, &Plain(0), None);
    assert_eq!(row(&sheet, 0), ["29", "30", "1", "2", "3", "4", "5"]);
    assert_eq!(said(&sheet, "weekday 0"), "6");
    assert_eq!(weeks(&sheet), ["49", "50", "51", "52", "53", "1"]);
    // Six weeks of one month: it starts on the last day of a week.
    let sheet = Calendar::default().sheet(STYLE, Day::new(2026, 3, 1), &Plain(0), None);
    assert_eq!(row(&sheet, 0)[6], "1");
    assert_eq!(row(&sheet, 5), ["30", "31", "1", "2", "3", "4", "5"]);
    // Four weeks and nothing over, in a February that begins with one.
    let sheet = Calendar::default().sheet(STYLE, Day::new(2027, 2, 10), &Plain(0), None);
    assert_eq!(row(&sheet, 0)[0], "1");
    assert_eq!(row(&sheet, 3)[6], "28");
    assert_eq!(row(&sheet, 4)[0], "1");
    // As Windows has it, without weeks' numbers.
    let bare = Style {
        week_numbers: false,
        ..STYLE
    };
    let windows = Calendar::default().sheet(bare, today, &Plain(5), None);
    assert_eq!(said(&windows, "weekday 0"), "5");
    assert!(windows.find("week 0").is_none());
    assert!(windows.height == sheet.height && windows.width == sheet.width);
}

#[test]
fn months_turn_and_today_is_followed_past_midnight() {
    let mut calendar = Calendar::default();
    let eve = Day::new(2026, 12, 31);
    let title = |calendar: &Calendar, today| {
        said(&calendar.sheet(STYLE, today, &Plain(0), None), "title")
    };
    let marked = |sheet: &Sheet| {
        let marks = sheet
            .parts
            .iter()
            .filter(|p| matches!(p.look, Look::Mark { .. }));
        marks.map(|part| part.name.clone()).collect::<Vec<_>>()
    };
    // Left alone, it goes on to the next month and year with the day.
    assert_eq!(title(&calendar, eve), "2026-12");
    assert_eq!(title(&calendar, eve.plus(1)), "2027-01");
    // Turned, it stays where it was turned to, and today is marked where it shows.
    calendar.turn(-1, eve);
    assert_eq!(title(&calendar, eve), "2026-11");
    assert_eq!(title(&calendar, eve.plus(1)), "2026-11");
    let sheet = calendar.sheet(STYLE, eve, &Plain(0), None);
    assert_eq!(said(&sheet, "date"), "Back to today");
    assert!(marked(&sheet).is_empty());
    // Turned back by hand is the same as never turned.
    calendar.turn(1, eve);
    assert_eq!(title(&calendar, eve.plus(1)), "2027-01");
    calendar.turn(14, eve);
    assert_eq!(title(&calendar, eve), "2028-02");
    let leap = calendar.sheet(STYLE, eve, &Plain(0), None);
    assert!((0..42).any(|n| leap.find(&format!("day {n}")).unwrap().name == "2028-02-29"));
    calendar.back();
    let sheet = calendar.sheet(STYLE, eve, &Plain(0), None);
    assert_eq!(marked(&sheet), ["2026-12-31, today"]);
    assert_eq!(said(&sheet, "date"), "2026-12-31");
    calendar.turn(i32::MAX, eve);
    assert_eq!(title(&calendar, eve), "9998-12");
    calendar.turn(i32::MIN, eve);
    assert_eq!(title(&calendar, eve), "1602-01");
}

#[test]
fn weekends_are_where_people_are() {
    let weekend = |region| {
        (0..7)
            .filter(|day| is_weekend(region, *day))
            .collect::<Vec<u8>>()
    };
    assert_eq!(weekend("en-US"), [5, 6]);
    assert_eq!(weekend("ar-SA"), [4, 5]);
    assert_eq!(weekend("hi-IN"), [6]);
    assert_eq!(weekend("zh-Hans-CN"), [5, 6]);
}

#[test]
fn events_are_marked_and_listed() {
    let today = Day::new(2026, 12, 28);
    let at = |day: i64, minutes: i64| (today.number() + day) * 86_400 + minutes * 60;
    let entry = |start, end, whole_day, title: &str| Entry {
        start,
        end,
        whole_day,
        title: title.into(),
        color: 0,
        own: 0,
    };
    let mut entries = vec![
        entry(at(2, 0), at(3, 0), true, "Holiday"),
        entry(at(0, 570), at(0, 600), false, "Dentist"),
        entry(at(2, 1380), at(3, 60), false, "Party"),
    ];
    let mut calendar = Calendar::default();
    let show = |calendar: &Calendar, entries: &[Entry], trouble| {
        let agenda = Agenda {
            entries,
            known: true,
            trouble,
            own: None,
        };
        calendar.sheet(STYLE, today, &Plain(0), Some(agenda))
    };
    let listed = |sheet: &Sheet| {
        let parts = sheet.parts.iter();
        let parts = parts.filter(|p| p.role == Role::Text && p.id.starts_with("event"));
        parts.map(|p| p.name.clone()).collect::<Vec<_>>().join("|")
    };
    // Without calendars there's nothing of it.
    let plain = calendar.sheet(STYLE, today, &Plain(0), None);
    let dotted = "28 0 30 0 30 1 31 0";
    assert!(
        !plain
            .parts
            .iter()
            .any(|p| p.id.starts_with("event") || p.id.starts_with("on "))
    );
    let sheet = show(&calendar, &entries, None);
    assert_eq!(listed(&sheet), "Today|9:30 Dentist");
    // Tomorrow's are under today's.
    let tomorrow = [
        entries.clone(),
        vec![entry(at(1, 60), at(1, 90), false, "Run")],
    ]
    .concat();
    assert_eq!(
        listed(&show(&calendar, &tomorrow, None)),
        "Today|9:30 Dentist|Tomorrow|1:00 Run"
    );
    assert!(sheet.height > plain.height);
    // The 28th is day 28 from November 30th on. Today's disc has no room for a dot.
    let ids = |sheet: &Sheet, of: &str| {
        let ids = sheet.parts.iter().filter_map(|p| p.id.strip_prefix(of));
        ids.map(str::to_owned).collect::<Vec<_>>().join(" ")
    };
    // Every day can be pressed, and today's has room for its dot too.
    assert_eq!(ids(&sheet, "on ").split(' ').count(), 42);
    assert_eq!(ids(&sheet, "dot "), dotted);
    let press = sheet.find("on 30").unwrap();
    assert_eq!(press.name, "2026-12-30, 2 events");
    assert_eq!(Does::of(press), Some(Does::Day(today.number() + 2)));
    // One that goes on past midnight is on both days.
    calendar.pick(today.plus(2));
    let sheet = show(&calendar, &entries, None);
    assert_eq!(listed(&sheet), "2026-12-30|All day Holiday|23:00 Party");
    assert!(sheet.find("picked").is_some());
    calendar.pick(today.plus(3));
    assert_eq!(
        listed(&show(&calendar, &entries, None)),
        "2026-12-31|To 1:00 Party"
    );
    calendar.pick(today.plus(1));
    let sheet = show(&calendar, &entries, Some("a.example: it can't be reached"));
    assert_eq!(
        listed(&sheet),
        "2026-12-29|Nothing known for this day|a.example: it can't be reached"
    );
    // Another month starts with its first event, or its first day.
    entries.push(entry(at(20, 600), at(20, 660), false, "Trip"));
    calendar.turn(1, today);
    assert_eq!(
        listed(&show(&calendar, &entries, None)),
        "2027-01-17|10:00 Trip"
    );
    calendar.turn(1, today);
    assert_eq!(
        listed(&show(&calendar, &entries, None)),
        "2027-02-01|Nothing on this day"
    );
    calendar.back();
    entries.extend((0..15).map(|n| entry(at(0, 700 + n), at(0, 800), false, "More")));
    assert!(listed(&show(&calendar, &entries, None)).ends_with("|and 5 more"));
    let days = calendar.days(FirstDay::Monday, today, &Plain(0));
    assert_eq!(days, [Day::new(2026, 11, 30), Day::new(2027, 1, 10)]);
}
