//! Calendars that others publish as iCalendar files: what's in one, and what of it is on which day here. Repeating events,
//! exceptions to them and the time zones a file describes are worked out for the days that are asked about.

use quartz_widget::Day;

const DAY: i64 = 86_400;
/// The most that's read of a file. Years of a full calendar are about a tenth of it.
pub const MOST: usize = 8 << 20;
/// Longer titles aren't read to their end.
const TITLE: usize = 200;

/// A moment as it's written: seconds since 1970 on the clock of its zone.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Moment {
    wall: i64,
    zone: Clock,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Clock {
    /// Here, wherever that is.
    Here,
    Utc,
    /// One the file describes.
    Zone(usize),
    /// A whole day, which is the same everywhere.
    Date,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Every {
    Day,
    Week,
    Month,
    Year,
}

#[derive(Clone, Debug, PartialEq)]
struct Rule {
    every: Every,
    interval: i64,
    count: Option<u32>,
    until: Option<Moment>,
    /// Which one of the month or year, 0 for all, and the day of the week from Monday.
    days: Vec<(i64, u8)>,
    month_days: Vec<i64>,
    months: Vec<u8>,
    positions: Vec<i64>,
    week_start: u8,
}

#[derive(Clone, Debug)]
struct Event {
    id: String,
    title: String,
    start: Moment,
    /// In seconds.
    length: i64,
    rule: Option<Rule>,
    more: Vec<Moment>,
    without: Vec<Moment>,
    /// Which one of a repeating event it stands for.
    instead: Option<Moment>,
    cancelled: bool,
}

/// When the clocks of a zone change, and to what.
#[derive(Clone, Debug)]
struct Change {
    start: i64,
    from: i64,
    to: i64,
    rule: Option<Rule>,
    more: Vec<i64>,
}

#[derive(Clone, Debug, Default)]
struct Zone {
    name: String,
    changes: Vec<Change>,
}

/// All of one file.
#[derive(Clone, Debug, Default)]
pub struct Feed {
    zones: Vec<Zone>,
    events: Vec<Event>,
}

/// Something on a day here, in seconds since 1970 by the clock on the wall.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Entry {
    pub start: i64,
    pub end: i64,
    pub whole_day: bool,
    pub title: String,
    /// The accent, or one of the colours of one's own events.
    pub color: u8,
    /// The id of one of one's own, 0 for one of a calendar that's only read.
    pub own: u64,
}

impl Entry {
    /// Whether some of it is on this day. One that ends at midnight isn't on the next.
    pub fn is_on(&self, day: Day) -> bool {
        let from = day.number() * DAY;
        self.start < from + DAY && (self.end > from || self.start >= from)
    }
}

/// How long before an event it's on the bar, and how long after it began.
const SOON: i64 = 60 * 60;
const BEGAN: i64 = 5 * 60;

/// The next one there is to be told of at this time, by the clock on the wall, and in how many minutes it is.
pub fn soon(all: &[Entry], now: i64) -> Option<(&Entry, i64)> {
    let timed = all.iter().filter(|entry| !entry.whole_day);
    let near = timed.filter(|entry| (now - BEGAN + 1..=now + SOON).contains(&entry.start));
    // One that's still to come goes before one that began.
    let next = near.min_by_key(|entry| (entry.start <= now, entry.start))?;
    Some((
        next,
        (next.start - now).max(0).div_euclid(60) + i64::from((next.start - now).max(0) % 60 > 0),
    ))
}

/// Whether something began after the first of these times, up to the second.
pub fn begins(all: &[Entry], since: i64, now: i64) -> bool {
    all.iter()
        .any(|entry| !entry.whole_day && (since + 1..=now).contains(&entry.start))
}

/// In how many seconds `soon` says something else.
pub fn changes(all: &[Entry], now: i64) -> Option<i64> {
    let next = soon(all, now).map(|(entry, _)| match entry.start - now {
        begun @ ..=0 => begun + BEGAN,
        wait => (wait - 1) % 60 + 1,
    });
    let timed = all.iter().filter(|entry| !entry.whole_day);
    let begins = timed.map(|entry| entry.start - SOON - now);
    begins.filter(|wait| *wait > 0).chain(next).min()
}

/// `NAME;KEY=value;KEY="value":the rest`
struct Line<'a> {
    name: String,
    keys: Vec<(String, &'a str)>,
    value: &'a str,
}

fn line(text: &str) -> Option<Line<'_>> {
    let mut quoted = false;
    let mut cuts = vec![0];
    let mut end = None;
    for (at, letter) in text.char_indices() {
        match letter {
            '"' => quoted = !quoted,
            ';' if !quoted => cuts.push(at + 1),
            ':' if !quoted => {
                end = Some(at);
                break;
            }
            _ => {}
        }
    }
    let end = end?;
    let mut parts = cuts.iter().enumerate().map(|(number, from)| {
        let to = cuts.get(number + 1).map_or(end, |next| next - 1);
        &text[*from..to]
    });
    let name = parts.next()?.to_ascii_uppercase();
    let keys = parts.filter_map(|part| {
        let (key, value) = part.split_once('=')?;
        Some((key.to_ascii_uppercase(), value.trim_matches('"')))
    });
    Some(Line {
        name,
        keys: keys.collect(),
        value: &text[end + 1..],
    })
}

/// Long lines go on in the next one after a space.
fn unfold(text: &str) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for line in text.lines() {
        match (line.strip_prefix([' ', '\t']), all.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ => all.push(line.to_owned()),
        }
    }
    all
}

/// Without what's put before some letters, and on one line.
fn plain(text: &str) -> String {
    let mut all = String::new();
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '\\' => match letters.next() {
                Some('n' | 'N') => all.push(' '),
                Some(other) => all.push(other),
                None => {}
            },
            other if other.is_control() => all.push(' '),
            other => all.push(other),
        }
    }
    let words: Vec<_> = all.split_whitespace().collect();
    words.join(" ").chars().take(TITLE).collect()
}

/// `20261228`, or with `T093000` after it, and maybe a `Z`.
fn moment(text: &str, zone: Clock) -> Option<Moment> {
    let text = text.trim();
    let digits = |from: usize, to: usize| -> Option<i64> {
        let part = text.get(from..to)?;
        let good = part.bytes().all(|byte| byte.is_ascii_digit());
        good.then(|| part.parse().ok()).flatten()
    };
    let (year, month, day) = (digits(0, 4)?, digits(4, 6)?, digits(6, 8)?);
    let day = Day::new(year as i32, month as u8, day as u8);
    if day.month == 0 || Day::from_number(day.number()) != day {
        return None;
    }
    let midnight = day.number() * DAY;
    if text.len() == 8 {
        return Some(Moment {
            wall: midnight,
            zone: Clock::Date,
        });
    }
    if text.as_bytes().get(8) != Some(&b'T') {
        return None;
    }
    let (hour, minute) = (digits(9, 11)?, digits(11, 13)?);
    let second = digits(13, 15).unwrap_or(0);
    if hour > 23 || minute > 59 {
        return None;
    }
    Some(Moment {
        wall: midnight + hour * 3600 + minute * 60 + second.min(59),
        zone: if text.ends_with(['Z', 'z']) {
            Clock::Utc
        } else {
            zone
        },
    })
}

/// `P1DT2H30M`, `P2W` or `-PT15M`, in seconds.
fn length(text: &str) -> Option<i64> {
    let text = text.trim();
    let (sign, text) = match text.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text.strip_prefix('+').unwrap_or(text)),
    };
    let (mut all, mut number) = (0i64, 0i64);
    for letter in text.strip_prefix('P')?.chars() {
        let unit = match letter {
            '0'..='9' => {
                number = (number * 10 + i64::from(letter as u8 - b'0')).min(1_000_000);
                continue;
            }
            'T' => continue,
            'W' => 7 * DAY,
            'D' => DAY,
            'H' => 3600,
            'M' => 60,
            'S' => 1,
            _ => return None,
        };
        all += number * unit;
        number = 0;
    }
    Some(sign * all)
}

/// `-0300`, in seconds.
fn offset(text: &str) -> Option<i64> {
    let text = text.trim();
    let sign = if text.starts_with('-') { -1 } else { 1 };
    let digits = text.trim_start_matches(['-', '+']);
    let part = |from: usize| digits.get(from..from + 2)?.parse::<i64>().ok();
    let seconds = part(4).unwrap_or(0);
    Some(sign * (part(0)? * 3600 + part(2)? * 60 + seconds))
}

fn weekday(text: &str) -> Option<u8> {
    let all = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];
    Some(all.iter().position(|day| *day == text)? as u8)
}

/// None for one that says something we can't follow, so that nothing is shown on days it isn't on.
fn rule(text: &str, zone: Clock) -> Option<Rule> {
    let mut rule = Rule {
        every: Every::Day,
        interval: 1,
        count: None,
        until: None,
        days: Vec::new(),
        month_days: Vec::new(),
        months: Vec::new(),
        positions: Vec::new(),
        week_start: 0,
    };
    let mut every = None;
    let text = text.trim().to_ascii_uppercase();
    for part in text.split(';').filter(|part| !part.is_empty()) {
        let (key, value) = part.split_once('=')?;
        let numbers = || -> Option<Vec<i64>> {
            value
                .split(',')
                .map(|one| one.trim().parse().ok())
                .collect()
        };
        match key {
            "FREQ" => {
                every = Some(match value {
                    "DAILY" => Every::Day,
                    "WEEKLY" => Every::Week,
                    "MONTHLY" => Every::Month,
                    "YEARLY" => Every::Year,
                    _ => return None,
                });
            }
            "INTERVAL" => {
                rule.interval = value.parse().ok().filter(|n| (1..=10_000).contains(n))?
            }
            "COUNT" => rule.count = Some(value.parse().ok()?),
            "UNTIL" => rule.until = Some(moment(value, zone)?),
            "WKST" => rule.week_start = weekday(value)?,
            "BYMONTHDAY" => rule.month_days = numbers()?,
            "BYSETPOS" => rule.positions = numbers()?,
            "BYMONTH" => {
                let months = numbers()?.into_iter();
                rule.months = months.map(|month| month.clamp(1, 12) as u8).collect();
            }
            "BYDAY" => {
                for one in value.split(',') {
                    let cut = one
                        .len()
                        .checked_sub(2)
                        .filter(|at| one.is_char_boundary(*at))?;
                    let (which, day) = one.split_at(cut);
                    let which = if which.is_empty() {
                        0
                    } else {
                        which.parse().ok()?
                    };
                    rule.days.push((which, weekday(day)?));
                }
            }
            _ if key.starts_with("X-") => {}
            _ => return None,
        }
    }
    rule.every = every?;
    Some(rule)
}

fn month_start(count: i64) -> Day {
    Day::new(
        count.div_euclid(12) as i32,
        count.rem_euclid(12) as u8 + 1,
        1,
    )
}

impl Rule {
    /// Those of these days in a row that are the asked ones of the week: all, the second, the last.
    fn weekdays(&self, from: i64, to: i64) -> Vec<i64> {
        let mut all = Vec::new();
        for (which, day) in &self.days {
            let first = from
                + (i64::from(*day) - i64::from(Day::from_number(from).weekday())).rem_euclid(7);
            let there: Vec<i64> = (first..to).step_by(7).collect();
            match which {
                0 => all.extend(there),
                1.. => all.extend(there.get(*which as usize - 1)),
                _ => all.extend(
                    there
                        .len()
                        .checked_sub(which.unsigned_abs() as usize)
                        .map(|at| there[at]),
                ),
            }
        }
        all
    }

    fn in_month(&self, month: i64, start: Day) -> Vec<i64> {
        let (from, to) = (month_start(month).number(), month_start(month + 1).number());
        let mut dates: Vec<i64> = Vec::new();
        for day in &self.month_days {
            dates.push(if *day > 0 { from + day - 1 } else { to + day });
        }
        dates.retain(|day| (from..to).contains(day));
        if self.days.is_empty() {
            if self.month_days.is_empty() {
                let same = from + i64::from(start.day) - 1;
                return (same < to).then_some(same).into_iter().collect();
            }
            return dates;
        }
        let mut all = self.weekdays(from, to);
        if !self.month_days.is_empty() {
            all.retain(|day| dates.contains(day));
        }
        all
    }

    /// The days of its `turn`th time round, in order.
    fn round(&self, turn: i64, start: Day) -> Vec<i64> {
        let by = turn * self.interval;
        let is_month = |day: &i64| {
            self.months.is_empty() || self.months.contains(&Day::from_number(*day).month)
        };
        let month = i64::from(start.year) * 12 + i64::from(start.month) - 1;
        let mut all = match self.every {
            Every::Day => {
                let number = start.number() + by;
                let day = Day::from_number(number);
                let left = month_start(i64::from(day.year) * 12 + i64::from(day.month)).number();
                let on_date = self.month_days.is_empty()
                    || self
                        .month_days
                        .iter()
                        .any(|one| *one == i64::from(day.day) || left + one == number);
                let on_day =
                    self.days.is_empty() || self.days.iter().any(|(_, one)| *one == day.weekday());
                (on_date && on_day).then_some(number).into_iter().collect()
            }
            Every::Week => {
                let since = |day: u8| (i64::from(day) - i64::from(self.week_start)).rem_euclid(7);
                let first = start.number() - since(start.weekday()) + 7 * by;
                if self.days.is_empty() {
                    vec![first + since(start.weekday())]
                } else {
                    self.days
                        .iter()
                        .map(|(_, day)| first + since(*day))
                        .collect()
                }
            }
            Every::Month => self.in_month(month + by, start),
            Every::Year => {
                let year = i64::from(start.year) + by;
                if self.months.is_empty() && self.month_days.is_empty() && !self.days.is_empty() {
                    self.weekdays(
                        month_start(year * 12).number(),
                        month_start(year * 12 + 12).number(),
                    )
                } else if self.months.is_empty() && !self.month_days.is_empty() {
                    (0..12)
                        .flat_map(|month| self.in_month(year * 12 + month, start))
                        .collect()
                } else {
                    let own = [start.month];
                    let months = if self.months.is_empty() {
                        &own[..]
                    } else {
                        &self.months
                    };
                    let months = months.iter().map(|month| year * 12 + i64::from(*month) - 1);
                    months
                        .flat_map(|month| self.in_month(month, start))
                        .collect()
                }
            }
        };
        all.retain(is_month);
        all.sort_unstable();
        all.dedup();
        if !self.positions.is_empty() {
            let count = all.len() as i64;
            let at = |place: &i64| if *place > 0 { place - 1 } else { count + place };
            let mut wanted: Vec<i64> = self.positions.iter().map(at).collect();
            wanted.sort_unstable();
            wanted.dedup();
            let there = wanted.into_iter().filter(|at| (0..count).contains(at));
            all = there.map(|at| all[at as usize]).collect();
        }
        all
    }

    /// The days it's on from the first to the last of these. `ended` says whether one is past its end.
    fn days(&self, start: Day, from: i64, to: i64, ended: impl Fn(i64) -> bool) -> Vec<i64> {
        let first = start.number();
        let long = match self.every {
            Every::Day => 1,
            Every::Week => 7,
            Every::Month => 31,
            Every::Year => 366,
        } * self.interval;
        // Those before can be left out, unless they have to be counted.
        let skip = if self.count.is_some() {
            0
        } else {
            ((from - first) / long - 1).max(0)
        };
        let (mut all, mut counted) = (Vec::new(), 0);
        for turn in skip..skip + 40_000 {
            // Where the next round can't be before any more.
            let least = match self.every {
                Every::Day => turn * self.interval,
                Every::Week => (7 * self.interval * turn) - 7,
                Every::Month => 28 * self.interval * turn - 31,
                Every::Year => 365 * self.interval * turn - 366,
            };
            if first + least > to {
                break;
            }
            for day in self.round(turn, start) {
                if day < first {
                    continue;
                }
                if day > to || ended(day) || self.count.is_some_and(|count| counted >= count) {
                    return all;
                }
                counted += 1;
                if day >= from {
                    all.push(day);
                }
            }
        }
        all
    }
}

impl Zone {
    /// How far its clocks are ahead of UTC when they show this.
    fn ahead(&self, wall: i64) -> i64 {
        let last = |change: &Change| -> Option<i64> {
            let (day, time) = (change.start.div_euclid(DAY), change.start.rem_euclid(DAY));
            let mut all = vec![change.start];
            all.extend(&change.more);
            if let Some(rule) = &change.rule {
                let today = wall.div_euclid(DAY);
                // Those of zones end at a moment in UTC.
                let ended = |day: i64| {
                    rule.until.is_some_and(|until| {
                        let shift = if until.zone == Clock::Utc {
                            change.from
                        } else {
                            0
                        };
                        day * DAY + time > until.wall + shift
                    })
                };
                let days = rule.days(Day::from_number(day), today - 800, today, ended);
                all.extend(days.iter().map(|day| day * DAY + time));
            }
            all.into_iter().filter(|at| *at <= wall).max()
        };
        let now = self
            .changes
            .iter()
            .filter_map(|change| Some((last(change)?, change.to)));
        now.max_by_key(|(at, _)| *at).map_or_else(
            || {
                let first = self.changes.iter().min_by_key(|change| change.start);
                first.map_or(0, |change| change.from)
            },
            |(_, to)| to,
        )
    }
}

/// What's being read, inside of what.
#[derive(Default)]
struct Reading {
    title: String,
    id: String,
    start: Option<Moment>,
    end: Option<Moment>,
    length: Option<i64>,
    /// As the zone of the start has to be known first.
    rule: Option<String>,
    more: Vec<Moment>,
    without: Vec<Moment>,
    instead: Option<Moment>,
    cancelled: bool,
    from: i64,
    to: i64,
}

impl Feed {
    pub fn read(text: &str) -> Result<Self, String> {
        let text = text.trim_start_matches('\u{feff}').trim();
        let begins = text.get(..15).unwrap_or_default().to_ascii_uppercase();
        if begins != "BEGIN:VCALENDAR" {
            return Err("it isn't a calendar".into());
        }
        let ends = text.len().checked_sub(13).and_then(|at| text.get(at..));
        if !ends.is_some_and(|end| end.eq_ignore_ascii_case("END:VCALENDAR")) {
            return Err("it isn't all there".into());
        }
        let lines = unfold(text);
        let lines: Vec<Line> = lines.iter().filter_map(|text| line(text)).collect();
        let mut feed = Self::default();
        // Zones can come after what's in them.
        let is = |line: &Line, name: &str, value: &str| {
            line.name == name && line.value.trim().eq_ignore_ascii_case(value)
        };
        let mut inside = false;
        for line in &lines {
            if is(line, "BEGIN", "VTIMEZONE") {
                feed.zones.push(Zone::default());
                inside = true;
            } else if is(line, "END", "VTIMEZONE") {
                inside = false;
            } else if inside
                && line.name == "TZID"
                && let Some(zone) = feed.zones.last_mut()
            {
                zone.name = line.value.trim().into();
            }
        }
        let mut stack: Vec<String> = Vec::new();
        let (mut now, mut zone) = (Reading::default(), 0);
        for line in &lines {
            let value = line.value.trim().to_ascii_uppercase();
            match line.name.as_str() {
                "BEGIN" => {
                    if ["VEVENT", "STANDARD", "DAYLIGHT"].contains(&value.as_str()) {
                        now = Reading::default();
                    }
                    stack.push(value);
                    continue;
                }
                "END" => {
                    if stack.pop().as_deref() != Some(&value) {
                        return Err("something in it has no end".into());
                    }
                    match value.as_str() {
                        "VEVENT" => feed.events.extend(event(std::mem::take(&mut now))),
                        "STANDARD" | "DAYLIGHT" => {
                            let now = std::mem::take(&mut now);
                            if let (Some(zone), Some(start)) = (feed.zones.get_mut(zone), now.start)
                            {
                                zone.changes.push(Change {
                                    start: start.wall,
                                    from: now.from,
                                    to: now.to,
                                    rule: now.rule.and_then(|text| rule(&text, Clock::Here)),
                                    more: now.more.iter().map(|one| one.wall).collect(),
                                });
                            }
                        }
                        "VTIMEZONE" => zone += 1,
                        _ => {}
                    }
                    continue;
                }
                _ => {}
            }
            // An alarm in an event has some of the same names.
            let place = stack.last().map(String::as_str);
            if !matches!(place, Some("VEVENT" | "STANDARD" | "DAYLIGHT")) {
                continue;
            }
            let named = line.keys.iter().find(|(key, _)| key == "TZID");
            let clock = named.map_or(Clock::Here, |(_, name)| {
                let known = feed.zones.iter().position(|zone| zone.name == *name);
                match known {
                    Some(at) => Clock::Zone(at),
                    None if ["UTC", "Etc/UTC", "GMT"].contains(name) => Clock::Utc,
                    None => Clock::Here,
                }
            });
            let many = || {
                line.value
                    .split(',')
                    .filter_map(move |one| moment(one, clock))
            };
            match line.name.as_str() {
                "SUMMARY" => now.title = plain(line.value),
                "UID" => now.id = line.value.trim().into(),
                "DTSTART" => now.start = moment(line.value, clock),
                "DTEND" => now.end = moment(line.value, clock),
                "DURATION" => now.length = length(line.value),
                "RRULE" => now.rule = Some(line.value.into()),
                "RDATE" => now.more.extend(many()),
                "EXDATE" => now.without.extend(many()),
                "RECURRENCE-ID" => now.instead = moment(line.value, clock),
                "STATUS" => now.cancelled = value == "CANCELLED",
                "TZOFFSETFROM" => now.from = offset(line.value).unwrap_or(0),
                "TZOFFSETTO" => now.to = offset(line.value).unwrap_or(0),
                _ => {}
            }
        }
        Ok(feed)
    }

    /// What's on from one day to another, both with it, in the order it comes. `here` turns a moment in UTC into what the clock
    /// here shows then.
    pub fn between(&self, from: Day, to: Day, here: &dyn Fn(i64) -> i64) -> Vec<Entry> {
        let local = |moment: Moment| match moment.zone {
            Clock::Here | Clock::Date => moment.wall,
            Clock::Utc => here(moment.wall),
            Clock::Zone(at) => here(moment.wall - self.zones[at].ahead(moment.wall)),
        };
        let (first, last) = (from.number(), to.number());
        let (begin, end) = (first * DAY, (last + 1) * DAY);
        let mut all = Vec::new();
        for event in &self.events {
            let whole_day = event.start.zone == Clock::Date;
            let (day, time) = (
                event.start.wall.div_euclid(DAY),
                event.start.wall.rem_euclid(DAY),
            );
            // Clocks elsewhere are up to a day apart.
            let early = first - 2 - event.length / DAY;
            let mut moments = vec![event.start];
            if let Some(rule) = &event.rule {
                let ended = |day: i64| {
                    rule.until.is_some_and(|until| {
                        if until.zone == Clock::Date {
                            return day * DAY > until.wall;
                        }
                        let wall = day * DAY + time;
                        local(Moment {
                            wall,
                            ..event.start
                        }) > local(until)
                    })
                };
                let days = rule.days(Day::from_number(day), early, last + 2, ended);
                moments.extend(days.iter().map(|day| Moment {
                    wall: day * DAY + time,
                    ..event.start
                }));
            }
            moments.extend(&event.more);
            moments.retain(|moment| (early..=last + 2).contains(&moment.wall.div_euclid(DAY)));
            if moments.is_empty() || event.cancelled {
                continue;
            }
            // Those that something else is there for.
            let mut gone = event.without.clone();
            if event.instead.is_none() {
                let others = self.events.iter().filter(|other| other.id == event.id);
                gone.extend(others.filter_map(|other| other.instead));
            }
            let gone: Vec<_> = gone.iter().map(|one| (local(*one), one.zone)).collect();
            for moment in moments {
                let start = local(moment);
                let is_gone = |(at, zone): &(i64, Clock)| {
                    *at == start
                        || (*zone == Clock::Date && at.div_euclid(DAY) == start.div_euclid(DAY))
                };
                let entry = Entry {
                    start,
                    end: start + event.length,
                    whole_day,
                    title: event.title.clone(),
                    color: 0,
                    own: 0,
                };
                let there = entry.start < end && (entry.end > begin || entry.start >= begin);
                if there && !gone.iter().any(is_gone) && !all.contains(&entry) {
                    all.push(entry);
                }
            }
        }
        // Whole days first.
        all.sort_by(|a, b| (!a.whole_day, a).cmp(&(!b.whole_day, b)));
        all
    }
}

fn event(read: Reading) -> Option<Event> {
    let start = read.start?;
    let usual = if start.zone == Clock::Date { DAY } else { 0 };
    // The clocks of both ends are nearly always the same.
    let length = read.end.map(|end| end.wall - start.wall).or(read.length);
    let length = length.filter(|length| *length > 0).unwrap_or(usual);
    Some(Event {
        id: read.id,
        title: if read.title.is_empty() {
            "Busy".into()
        } else {
            read.title
        },
        start,
        length,
        rule: read.rule.and_then(|text| rule(&text, start.zone)),
        more: read.more,
        without: read.without,
        instead: read.instead,
        cancelled: read.cancelled,
    })
}

