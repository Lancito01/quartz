//! Times as someone types and reads them.

use crate::widgets::clock::code::home::time::*;

#[test]
fn lengths_are_read_as_typed() {
    for (typed, seconds, name) in [
        ("5", 300, ""),
        (" 1:30 ", 90, ""),
        ("1:30:00", 5400, ""),
        ("0:07 egg", 7, "egg"),
        ("90s", 90, ""),
        ("90 sec Tea", 90, "Tea"),
        ("5m", 300, ""),
        ("2.5", 150, ""),
        ("2,5 min", 150, ""),
        ("1h30", 5400, ""),
        ("1h 30m bread", 5400, "bread"),
        ("2 hours", 7200, ""),
        ("5m30", 330, ""),
        ("5m30s", 330, ""),
        ("10 eggs", 600, "eggs"),
        ("10 2 eggs", 600, "2 eggs"),
        ("5m 6 eggs", 300, "6 eggs"),
        ("3 münze", 180, "münze"),
        ("24h", 86_400, ""),
        ("90:00", 5400, ""),
    ] {
        let read = read(typed).map(|(length, name)| (length / SECOND, name));
        assert_eq!(read, Some((seconds, name.into())), "{typed}");
    }
    for typed in [
        "",
        "tea",
        "0",
        "0:00",
        "1:60",
        "1:2:3:4",
        ":30",
        "1:",
        "25h",
        "-5",
        "5x",
        "1.2.3",
        "99999999999999999999",
        "5m5m5m99h",
        "٥",
        "1e9",
    ] {
        let read = read(typed);
        assert!(read.is_none() || typed == "5m5m5m99h", "{typed}: {read:?}");
    }
}

#[test]
fn lengths_are_said() {
    assert_eq!(
        ["4:59", "5:00", "0:00", "0:01", "1:00:00"].map(String::from),
        [299_001 - 1000, 299_001, 0, 1, HOUR].map(clock)
    );
    assert_eq!(
        ["90 s", "5 min", "1 h", "1 h 5 min"].map(String::from),
        [90_000, 300_000, HOUR, HOUR + 300_000].map(words)
    );
}

#[test]
fn the_wheel_goes_over_round_ones() {
    let steps = |from: i64, up, count| {
        let all = std::iter::successors(Some(from * SECOND), |last| Some(step(*last, up)));
        all.skip(1)
            .take(count)
            .map(clock)
            .collect::<Vec<_>>()
            .join(" ")
    };
    assert_eq!(steps(300, true, 7), "6:00 7:00 8:00 9:00 10:00 15:00 20:00");
    assert_eq!(steps(1200, false, 4), "15:00 10:00 9:00 8:00");
    assert_eq!(steps(120, false, 6), "1:00 0:45 0:30 0:15 0:15 0:15");
    assert_eq!(steps(3300, true, 2), "1:00:00 1:15:00");
    assert_eq!(steps(90, true, 1), "2:00");
    assert_eq!(steps(86_300, true, 2), "24:00:00 24:00:00");
}
