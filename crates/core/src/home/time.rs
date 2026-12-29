//! Lengths of time as people type and read them.

/// All in milliseconds, like every time here.
pub const SECOND: i64 = 1000;
pub const MINUTE: i64 = 60 * SECOND;
pub const HOUR: i64 = 60 * MINUTE;
/// What a timer can be set to.
pub const SHORTEST: i64 = SECOND;
pub const LONGEST: i64 = 24 * HOUR;

/// Seconds as they're counted down: 0 only once it's over.
pub fn seconds(left: i64) -> i64 {
    left.max(0).unsigned_abs().div_ceil(SECOND as u64) as i64
}

/// Like `4:59` or `1:04:59`.
pub fn clock(left: i64) -> String {
    let all = seconds(left);
    let (hours, minutes, seconds) = (all / 3600, all / 60 % 60, all % 60);
    match hours {
        0 => format!("{minutes}:{seconds:02}"),
        _ => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}

/// Like `1 h 5 min`, or `90 s` for what isn't whole minutes.
pub fn words(length: i64) -> String {
    let all = seconds(length);
    let (hours, minutes) = (all / 3600, all / 60 % 60);
    match (hours, minutes) {
        _ if all % 60 != 0 && all < 600 => format!("{all} s"),
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

fn unit(word: &str) -> Option<i64> {
    Some(match word.to_lowercase().as_str() {
        "h" | "hr" | "hrs" | "hour" | "hours" => HOUR,
        "m" | "min" | "mins" | "minute" | "minutes" => MINUTE,
        "s" | "sec" | "secs" | "second" | "seconds" => SECOND,
        _ => return None,
    })
}

/// What's typed for a timer: `5` for minutes, `1:30`, `90s` or `1h 20m`, and a name after it.
pub fn read(typed: &str) -> Option<(i64, String)> {
    let typed = typed.trim();
    let (first, after) = typed.split_once(' ').unwrap_or((typed, ""));
    if first.contains(':') {
        let parts: Vec<&str> = first.split(':').collect();
        let digits =
            |part: &&str| (1..=4).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit());
        if !(2..=3).contains(&parts.len()) || !parts.iter().all(digits) {
            return None;
        }
        let parts: Vec<i64> = parts.iter().map(|part| part.parse().unwrap_or(0)).collect();
        if parts[1..].iter().any(|part| *part > 59) {
            return None;
        }
        let all = parts.iter().fold(0, |all, part| all * 60 + part) * SECOND;
        return fits(all as f64, after);
    }
    let (mut all, mut last) = (0.0, i64::MAX);
    let mut rest = typed;
    loop {
        let end = rest
            .find(|c: char| !c.is_ascii_digit() && !".,".contains(c))
            .unwrap_or(rest.len());
        let Ok(number) = rest[..end].replace(',', ".").parse::<f64>() else {
            break;
        };
        let more = rest[end..].trim_start();
        let word = more
            .find(|c: char| !c.is_alphabetic())
            .unwrap_or(more.len());
        let (kind, next) = match (unit(&more[..word]), last) {
            (Some(kind), _) => (kind, &more[word..]),
            // The 30 of `1h30`, but not that of `1h 30 eggs`.
            (None, HOUR) if more.is_empty() => (MINUTE, more),
            (None, MINUTE) if more.is_empty() => (SECOND, more),
            (None, i64::MAX) if more.is_empty() || rest[end..].starts_with(' ') => (MINUTE, more),
            _ => break,
        };
        if kind >= last {
            break;
        }
        (all, last, rest) = (all + number * kind as f64, kind, next.trim_start());
        if rest == more {
            break;
        }
    }
    if last == i64::MAX {
        return None;
    }
    fits(all, rest)
}

fn fits(all: f64, name: &str) -> Option<(i64, String)> {
    let range = SHORTEST as f64..=LONGEST as f64;
    range
        .contains(&all)
        .then(|| (all.round() as i64, name.trim().into()))
}

/// The next length up or down by a step of the wheel, on round numbers.
pub fn step(length: i64, up: bool) -> i64 {
    // From below, a length counts to the smaller steps.
    let at = if up { length } else { length - 1 };
    let by = match at {
        ..MINUTE => 15 * SECOND,
        ..600_000 => MINUTE,
        ..HOUR => 5 * MINUTE,
        _ => 15 * MINUTE,
    };
    let to = match up {
        true => (length.div_euclid(by) + 1) * by,
        false => (length - 1).div_euclid(by) * by,
    };
    to.clamp(15 * SECOND, LONGEST)
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
