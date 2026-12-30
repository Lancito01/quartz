//! Calendars as other programs write them.

use crate::widgets::clock::code::events::*;
use quartz_widget::Day;

const DAY: i64 = 86_400;

fn feed(inside: &str) -> Feed {
    let text = format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{}\r\nEND:VCALENDAR\r\n",
        inside.trim()
    );
    Feed::read(&text).unwrap()
}

fn event(lines: &str) -> String {
    format!("BEGIN:VEVENT\n{}\nEND:VEVENT\n", lines.trim())
}

/// Three hours behind UTC all year.
fn here(utc: i64) -> i64 {
    utc - 3 * 3600
}

fn day(text: &str) -> Day {
    Day::parse(text).unwrap()
}

/// `12-28 09:30 Title`, or without a time.
fn shown(feed: &Feed, from: &str, to: &str) -> Vec<String> {
    let all = feed.between(day(from), day(to), &here);
    let say = |entry: &Entry| {
        let on = Day::from_number(entry.start.div_euclid(DAY));
        let time = entry.start.rem_euclid(DAY) / 60;
        let time = if entry.whole_day {
            String::new()
        } else {
            format!(" {:02}:{:02}", time / 60, time % 60)
        };
        format!("{:02}-{:02}{time} {}", on.month, on.day, entry.title)
    };
    all.iter().map(say).collect()
}

fn dates(start: &str, rule: &str, from: &str, to: &str) -> String {
    let feed = feed(&event(&format!(
        "DTSTART;VALUE=DATE:{start}\nRRULE:{rule}\nSUMMARY:x"
    )));
    let all = shown(&feed, from, to);
    all.iter()
        .map(|one| &one[..5])
        .collect::<Vec<_>>()
        .join(" ")
}

const NEW_YORK: &str = "BEGIN:VTIMEZONE\nTZID:New York\nBEGIN:DAYLIGHT\nDTSTART:20070311T020000\nRRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU\nTZOFFSETFROM:-0500\nTZOFFSETTO:-0400\nEND:DAYLIGHT\nBEGIN:STANDARD\nDTSTART:20071104T020000\nRRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=1SU\nTZOFFSETFROM:-0400\nTZOFFSETTO:-0500\nEND:STANDARD\nEND:VTIMEZONE\n";

#[test]
fn times_are_those_here() {
    let all = [
        "DTSTART:20261228T123000Z\nDTEND:20261228T133000Z\nSUMMARY:Utc",
        "DTSTART:20261228T100000\nDURATION:PT45M\nSUMMARY:Floating",
        "DTSTART;TZID=\"New York\":20261228T100000\nSUMMARY:Winter",
        "DTSTART;TZID=New York:20260628T100000\nSUMMARY:Summer",
        "DTSTART;TZID=Nowhere:20261228T110000\nSUMMARY:Unknown zone",
        "DTSTART;VALUE=DATE:20261228\nSUMMARY:Whole",
        // Early in UTC is the evening before here.
        "DTSTART:20261228T010000Z\nSUMMARY:Night",
    ];
    // The zone comes after them.
    let feed = feed(&(all.map(event).concat() + NEW_YORK));
    let december = shown(&feed, "2026-12-28", "2026-12-28");
    assert_eq!(
        december,
        [
            "12-28 Whole",
            "12-28 09:30 Utc",
            "12-28 10:00 Floating",
            "12-28 11:00 Unknown zone",
            "12-28 12:00 Winter"
        ]
    );
    assert_eq!(
        shown(&feed, "2026-06-28", "2026-06-28"),
        ["06-28 11:00 Summer"]
    );
    assert_eq!(
        shown(&feed, "2026-12-27", "2026-12-27"),
        ["12-27 22:00 Night"]
    );
}

#[test]
fn a_repeating_one_keeps_its_time_when_clocks_change_there() {
    let text = "DTSTART;TZID=New York:20261026T100000\nRRULE:FREQ=WEEKLY\nSUMMARY:x";
    let feed = feed(&(NEW_YORK.to_owned() + &event(text)));
    let all = shown(&feed, "2026-10-26", "2026-11-03");
    assert_eq!(all, ["10-26 11:00 x", "11-02 12:00 x"]);
}

#[test]
fn rules_are_followed() {
    for (start, rule, from, to, wanted) in [
        (
            "20261201",
            "FREQ=DAILY;INTERVAL=10",
            "2026-12-01",
            "2026-12-31",
            "12-01 12-11 12-21 12-31",
        ),
        (
            "20200101",
            "FREQ=DAILY;BYDAY=MO,WE",
            "2026-12-28",
            "2027-01-04",
            "12-28 12-30 01-04",
        ),
        (
            "20261201",
            "FREQ=DAILY;COUNT=3",
            "2026-12-02",
            "2026-12-31",
            "12-02 12-03",
        ),
        (
            "20261201",
            "FREQ=DAILY;UNTIL=20261203",
            "2026-12-01",
            "2026-12-31",
            "12-01 12-02 12-03",
        ),
        (
            "20261201",
            "FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,SU",
            "2026-12-01",
            "2026-12-31",
            "12-01 12-06 12-15 12-20 12-29",
        ),
        // The same with weeks that start on Sunday.
        (
            "20261201",
            "FREQ=WEEKLY;INTERVAL=2;WKST=SU;BYDAY=TU,SU",
            "2026-12-01",
            "2026-12-31",
            "12-01 12-13 12-15 12-27 12-29",
        ),
        (
            "20260131",
            "FREQ=MONTHLY",
            "2026-01-01",
            "2026-05-31",
            "01-31 03-31 05-31",
        ),
        (
            "20260131",
            "FREQ=MONTHLY;BYMONTHDAY=-1",
            "2026-01-01",
            "2026-03-31",
            "01-31 02-28 03-31",
        ),
        (
            "20260101",
            "FREQ=MONTHLY;BYDAY=2TU",
            "2026-12-01",
            "2027-01-31",
            "12-08 01-12",
        ),
        (
            "20260101",
            "FREQ=MONTHLY;BYDAY=-1FR",
            "2026-12-01",
            "2027-01-31",
            "12-25 01-29",
        ),
        (
            "20260101",
            "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1",
            "2026-12-01",
            "2027-01-31",
            "12-31 01-29",
        ),
        (
            "20260213",
            "FREQ=MONTHLY;BYDAY=FR;BYMONTHDAY=13",
            "2026-01-01",
            "2026-12-31",
            "02-13 03-13 11-13",
        ),
        (
            "19800229",
            "FREQ=YEARLY",
            "2023-01-01",
            "2028-12-31",
            "02-29 02-29",
        ),
        (
            "20001126",
            "FREQ=YEARLY;BYMONTH=11;BYDAY=4TH",
            "2026-01-01",
            "2027-12-31",
            "11-26 11-25",
        ),
        (
            "20260105",
            "FREQ=YEARLY;BYDAY=1MO",
            "2026-01-01",
            "2027-12-31",
            "01-05 01-04",
        ),
        // Something we can't follow is only on its own day.
        (
            "20261201",
            "FREQ=YEARLY;BYWEEKNO=20",
            "2026-01-01",
            "2028-12-31",
            "12-01",
        ),
        (
            "20261201",
            "FREQ=HOURLY",
            "2026-01-01",
            "2028-12-31",
            "12-01",
        ),
    ] {
        assert_eq!(dates(start, rule, from, to), wanted, "{rule}");
    }
}

#[test]
fn single_ones_of_a_repeating_event_can_move_or_go() {
    let all = [
        "UID:a\nDTSTART:20261201T120000Z\nDTEND:20261201T130000Z\nRRULE:FREQ=DAILY;COUNT=6\nEXDATE:20261202T120000Z\nRDATE:20261220T120000Z\nSUMMARY:Daily",
        "UID:a\nRECURRENCE-ID:20261203T120000Z\nDTSTART:20261203T180000Z\nSUMMARY:Later that day",
        "UID:a\nRECURRENCE-ID:20261204T120000Z\nDTSTART:20261204T120000Z\nSTATUS:CANCELLED\nSUMMARY:Daily",
        // Another calendar's own.
        "UID:b\nRECURRENCE-ID:20261205T120000Z\nDTSTART:20261205T200000Z\nSUMMARY:Other",
    ];
    let feed = feed(&all.map(event).concat());
    assert_eq!(
        shown(&feed, "2026-12-01", "2026-12-31"),
        [
            "12-01 09:00 Daily",
            "12-03 15:00 Later that day",
            "12-05 09:00 Daily",
            "12-05 17:00 Other",
            "12-06 09:00 Daily",
            "12-20 09:00 Daily"
        ]
    );
}

#[test]
fn long_ones_are_on_every_day_they_last() {
    let all = [
        "DTSTART;VALUE=DATE:20261224\nDTEND;VALUE=DATE:20261227\nSUMMARY:Holiday",
        "DTSTART:20261225T230000Z\nDTEND:20261226T030000Z\nSUMMARY:Until midnight",
    ];
    let feed = feed(&all.map(event).concat());
    let on = |text: &str| {
        let all = feed.between(day(text), day(text), &here);
        assert!(all.iter().all(|entry| entry.is_on(day(text))));
        all.len()
    };
    let days = [
        "2026-12-23",
        "2026-12-24",
        "2026-12-25",
        "2026-12-26",
        "2026-12-27",
    ];
    assert_eq!(days.map(on), [0, 1, 2, 1, 0]);
}

#[test]
fn texts_are_read_as_they_are_meant() {
    let text = "DTSTART:20261228T120000Z\nSUMMARY;LANGUAGE=en;X=\"a:b;c\":Lunch\\, then\\n a w\n alk\\; all: day\nBEGIN:VALARM\nSUMMARY:No\nDURATION:PT5M\nEND:VALARM";
    assert_eq!(
        shown(&feed(&event(text)), "2026-12-28", "2026-12-28"),
        ["12-28 09:00 Lunch, then a walk; all: day"]
    );
    let nameless = feed(&event("DTSTART:20261228T120000Z"));
    assert_eq!(
        shown(&nameless, "2026-12-28", "2026-12-28"),
        ["12-28 09:00 Busy"]
    );
}

#[test]
fn what_makes_no_sense_does_no_harm() {
    for text in [
        "",
        "<html></html>",
        "é",
        "BEGIN:VCALENDAR",
        "BEGIN:VCALENDAR\nBEGIN:VEVENT\nEND:VCALENDAR",
        "BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:2026",
    ] {
        assert!(Feed::read(text).is_err(), "{text}");
    }
    for lines in [
        "SUMMARY:No start",
        "DTSTART:20261340T990000",
        "DTSTART:é0261228",
        "DTSTART;VALUE=DATE:20261228\nRRULE:FREQ=DAILY;INTERVAL=0",
        "DTSTART;VALUE=DATE:20261228\nRRULE:FREQ=MONTHLY;BYDAY=é,99MO,-99TU;BYMONTHDAY=77",
        "DTSTART;VALUE=DATE:20261228\nDTEND;VALUE=DATE:19990101",
        "DTSTART;VALUE=DATE:99991231\nRRULE:FREQ=YEARLY",
    ] {
        feed(&event(lines)).between(day("2026-12-01"), day("2027-01-31"), &here);
    }
}

#[test]
fn a_full_calendar_takes_no_time() {
    let one = |n: usize| {
        event(&format!(
            "UID:{n}\nDTSTART;TZID=New York:20100101T{:02}0000\nRRULE:FREQ=WEEKLY;BYDAY=MO,FR\nSUMMARY:{n}",
            n % 24
        ))
    };
    let feed = feed(&(NEW_YORK.to_owned() + &(0..300).map(one).collect::<String>()));
    let start = std::time::Instant::now();
    let all = feed.between(day("2026-11-30"), day("2027-01-10"), &here);
    assert!(all.len() >= 300 * 11, "{}", all.len());
    println!("{:?} for {}", start.elapsed(), all.len());
    assert!(start.elapsed().as_secs() < 2, "{:?}", start.elapsed());
}

#[test]
fn the_next_one_is_told_an_hour_before() {
    let entry = |start: i64, length: i64, whole_day, title: &str| Entry {
        start: start * 60,
        end: (start + length) * 60,
        whole_day,
        title: title.into(),
        color: 0,
        own: 0,
    };
    let all = [
        entry(0, 1440, true, "Holiday"),
        entry(600, 30, false, "First"),
        entry(620, 30, false, "Second"),
        entry(1440 + 540, 30, false, "Third"),
        entry(1440, 1440, true, "Monday"),
    ];
    let said = |now: i64| soon(&all, now).map(|(entry, left)| (entry.title.as_str(), left));
    // It sounds once, when the first begins.
    let first = soon(&all, 540 * 60).unwrap().0.start;
    assert!(begins(&all, first - 1, first) && !begins(&all, first, first + 30));
    assert!(!begins(&all, first - 60, first - 1));
    assert_eq!((said(539 * 60), changes(&all, 539 * 60)), (None, Some(60)));
    assert_eq!(
        (said(540 * 60), changes(&all, 540 * 60)),
        (Some(("First", 60)), Some(60))
    );
    // Always whole minutes, so that it's never too early.
    assert_eq!(
        (said(540 * 60 + 1), changes(&all, 540 * 60 + 1)),
        (Some(("First", 60)), Some(59))
    );
    assert_eq!(said(600 * 60 - 1), Some(("First", 1)));
    assert_eq!(said(600 * 60), Some(("Second", 20)));
    assert_eq!(said(620 * 60 + 299), Some(("Second", 0)));
    assert_eq!(said(620 * 60 + 300), None);
    // Each says when it's over, up to the last.
    let (mut now, mut turns) = (0, 0);
    while let Some(wait) = changes(&all, now) {
        assert!(wait > 0);
        now += wait;
        assert_ne!(said(now - 1), said(now), "{now}");
        turns += 1;
    }
    assert!(now > 1980 * 60 && turns > 100, "{now} {turns}");
}
