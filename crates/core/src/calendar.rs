//! The calendar on the clock's flyout: the dates, the weeks as ISO counts them, and what's on the sheet. Windows says how
//! things are called, through `Words`.

use crate::{
    events::Entry,
    flyout::{Act, Ink, Look, Part, Plate, Role, Sheet, Sign},
    home::{Desk, Do, Repeat, State, Which, desk::Draft, own},
    lay::{self, Column, NEAR, PAD, SMALL, aligned, part, text},
    panel::Rect,
    settings::FirstDay,
};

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

/// Months counted from the year 0, to go back and forth in.
fn count(day: Day) -> i32 {
    day.year * 12 + i32::from(day.month) - 1
}

fn month_of(count: i32) -> Day {
    Day::new(count.div_euclid(12), count.rem_euclid(12) as u8 + 1, 1)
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

/// Whether people there don't work on this day of the week. Windows doesn't say, so this is the list of Unicode's CLDR.
pub fn is_weekend(region: &str, weekday: u8) -> bool {
    let country = region
        .split(['-', '_'])
        .skip(1)
        .find(|part| part.len() == 2);
    let days: &[u8] = match country.unwrap_or_default() {
        "BH" | "DZ" | "EG" | "IL" | "IQ" | "JO" | "KW" | "LY" | "OM" | "QA" | "SA" | "SD"
        | "SY" | "YE" => &[4, 5],
        "AF" => &[3, 4],
        "IR" => &[4],
        "IN" | "UG" => &[6],
        _ => &[5, 6],
    };
    days.contains(&weekday)
}

/// As the settings ask.
#[derive(Clone, Copy)]
pub struct Style {
    pub rem: f32,
    pub first_day: FirstDay,
    pub week_numbers: bool,
}

/// What's on in the days shown.
#[derive(Clone, Copy, Default)]
pub struct Agenda<'a> {
    pub entries: &'a [Entry],
    /// Whether the calendars were read by now.
    pub known: bool,
    pub trouble: Option<&'a str>,
    /// What's in the editor for one's own events. Without it they can only be looked at.
    pub own: Option<(&'a Desk, &'a State)>,
}

/// The first and the last year it goes to, which Windows can still name the days around.
const YEARS: [i32; 2] = [1602, 9998];

/// Which month is being looked at.
#[derive(Debug, Default)]
pub struct Calendar {
    /// Counted as `count` does. Without one it's today's, also after midnight has made that another.
    away: Option<i32>,
    /// The day whose events are shown.
    picked: Option<Day>,
}

impl Calendar {
    fn shown(&self, today: Day) -> i32 {
        self.away.unwrap_or_else(|| count(today))
    }

    /// So many months on, or back.
    pub fn turn(&mut self, months: i32, today: Day) {
        let [first, last] = YEARS;
        let to = self.shown(today).saturating_add(months);
        let to = to.clamp(first * 12, last * 12 + 11);
        (self.away, self.picked) = (Some(to).filter(|to| *to != count(today)), None);
    }

    pub fn back(&mut self) {
        (self.away, self.picked) = (None, None);
    }

    pub fn pick(&mut self, day: Day) {
        self.picked = Some(day);
    }

    /// The first and the last day there is.
    pub fn days(&self, first_day: FirstDay, today: Day, words: &impl Words) -> [Day; 2] {
        let start = start(month_of(self.shown(today)), first_of_week(first_day, words));
        [start, start.plus(41)]
    }

    /// The day whose events are shown: another month's first with any, unless one was picked.
    fn day(&self, today: Day, agenda: &Agenda) -> Day {
        let Some(away) = self.away.filter(|_| self.picked.is_none()) else {
            return self.picked.unwrap_or(today);
        };
        let first = month_of(away);
        let mut days = (0..31).map(|at| first.plus(at));
        let any = days.find(|day| {
            day.month == first.month && agenda.entries.iter().any(|entry| entry.is_on(*day))
        });
        any.unwrap_or(first)
    }

    /// Without an `agenda`, no calendars are chosen, and it's only days.
    pub fn sheet(
        &self,
        style: Style,
        today: Day,
        words: &impl Words,
        agenda: Option<Agenda>,
    ) -> Sheet {
        let shown = self.shown(today);
        let month = month_of(shown);
        let mut column = Column::new(style.rem);
        head(&mut column, month, today, shown != count(today), words);
        let draft = agenda
            .and_then(|agenda| agenda.own)
            .and_then(|(desk, state)| Some((desk, state, desk.draft.as_ref()?)));
        let picked = agenda.map(|agenda| {
            // While one is in the editor, its day is the one that's marked.
            let day = draft.map(|(.., draft)| Day::from_number(draft.day));
            (agenda, day.unwrap_or_else(|| self.day(today, &agenda)))
        });
        grid(&mut column, style, month, today, words, picked);
        match (draft, picked) {
            (Some((desk, state, draft)), _) => editor(&mut column, words, desk, state, draft),
            (None, Some((agenda, day))) => list(&mut column, day, today, words, &agenda),
            _ => {}
        }
        let mut sheet = column.end();
        sheet.turned = shown;
        sheet
    }
}

/// The month and where today is, and the way to other months.
fn head(column: &mut Column, month: Day, today: Day, away: bool, words: &impl Words) {
    let rem = column.rem;
    let tile = column.tile(3.8 * rem, NEAR);
    column.put(part("head", tile, Look::Tile { lit: false }));
    let (side, apart) = (2.4 * rem, 0.5 * rem);
    let buttons = tile.end() - PAD * rem - 2.0 * side - apart;
    let left = Rect::new(tile.x, tile.y, buttons - apart - tile.x, tile.height);
    let name = "Back to today".to_owned();
    column.put(lay::press(
        "today",
        left,
        tile,
        rem,
        name,
        Role::Button,
        Act::Today,
    ));
    let x = tile.x + PAD * rem;
    let line = |y: f32, height: f32| Rect::new(x, tile.y + y * rem, left.end() - x, height * rem);
    let title = words.month(month);
    column.put(Part {
        name: title.clone(),
        role: Role::Text,
        ..part(
            "title",
            line(0.45, 1.7),
            lay::bold(&title, 1.25 * rem, Ink::Text),
        )
    });
    let (said, ink) = if away {
        ("Back to today".to_owned(), Ink::Accent)
    } else {
        (words.date(today), Ink::Quiet)
    };
    column.put(Part {
        name: said.clone(),
        role: Role::Text,
        ..part("date", line(2.15, 1.2), text(&said, SMALL * rem, ink))
    });
    let y = tile.y + (tile.height - side) / 2.0;
    for (id, name, sign, months, x) in [
        ("previous", "Previous month", Sign::Earlier, -1, buttons),
        ("next", "Next month", Sign::Later, 1, buttons + side + apart),
    ] {
        let look = Look::Round {
            sign,
            plate: Plate::Soft,
        };
        column.put(Part {
            name: name.into(),
            role: Role::Button,
            act: Some(Act::Month(months)),
            ..part(id, Rect::new(x, y, side, side), look)
        });
    }
}

fn first_of_week(first_day: FirstDay, words: &impl Words) -> u8 {
    match first_day {
        FirstDay::Auto => words.first_day(),
        FirstDay::Monday => 0,
        FirstDay::Saturday => 5,
        FirstDay::Sunday => 6,
    }
}

/// The day the first of the weeks starts on.
fn start(month: Day, first_day: u8) -> Day {
    let before = (month.weekday() + 7 - first_day) % 7;
    month.plus(-i64::from(before))
}

/// Six weeks, so that it's as tall for every month, under the names of the days.
fn grid(
    column: &mut Column,
    style: Style,
    month: Day,
    today: Day,
    words: &impl Words,
    picked: Option<(Agenda, Day)>,
) {
    let rem = column.rem;
    let (around, header, row, disc) = (0.4 * rem, 1.9 * rem, 2.9 * rem, 2.3 * rem);
    let tile = column.tile(2.0 * around + header + 6.0 * row, NEAR);
    column.put(part("month", tile, Look::Tile { lit: false }));
    let first_day = first_of_week(style.first_day, words);
    let weeks = if style.week_numbers { 2.4 * rem } else { 0.0 };
    let left = tile.x + around + weeks;
    let wide = (tile.end() - around - left) / 7.0;
    let weekend = |weekday| is_weekend(words.region(), weekday);
    let text = |said: &str, size: f32, bold: bool, ink: Ink| {
        aligned(self::text(said, size, ink), bold, 0.5)
    };
    let named = |id: String, name: String, rect: Rect, look: Look| Part {
        name,
        role: Role::Text,
        ..part(&id, rect, look)
    };
    let top = tile.y + around;
    for at in 0..7 {
        let weekday = (first_day + at) % 7;
        let [short, long] = words.weekday(weekday);
        let ink = if weekend(weekday) {
            Ink::Alert
        } else {
            Ink::Quiet
        };
        let rect = Rect::new(left + f32::from(at) * wide, top, wide, header);
        let look = text(&short, SMALL * rem, true, ink);
        column.put(named(format!("weekday {at}"), long, rect, look));
    }
    let start = start(month, first_day);
    for week in 0..6 {
        let y = top + header + week as f32 * row;
        let first = start.plus(7 * week);
        if style.week_numbers {
            // The week that most of the row is in, which is its Thursday's.
            let thursday = first.plus(i64::from((3 + 7 - first_day) % 7));
            let number = thursday.week().to_string();
            let rect = Rect::new(tile.x + around, y, weeks, row);
            let look = text(&number, SMALL * rem, false, Ink::Accent);
            let name = format!("Week {number}");
            column.put(named(format!("week {week}"), name, rect, look));
        }
        for at in 0..7 {
            let day = first.plus(at);
            let x = left + at as f32 * wide + (wide - disc) / 2.0;
            let rect = Rect::new(x, y + 0.05 * rem, disc, disc);
            let number = day.day.to_string();
            let mut name = words.date(day);
            let look = if day == today {
                name += ", today";
                Look::Mark {
                    text: number,
                    size: rem,
                }
            } else if day.month != month.month {
                text(&number, SMALL * rem, false, Ink::Quiet)
            } else if weekend(day.weekday()) {
                text(&number, rem, false, Ink::Alert)
            } else {
                text(&number, rem, false, Ink::Text)
            };
            let at = 7 * week + at;
            let Some((agenda, picked)) = picked else {
                column.put(named(format!("day {at}"), name, rect, look));
                continue;
            };
            let on: Vec<u8> = agenda
                .entries
                .iter()
                .filter(|entry| entry.is_on(day))
                .map(|entry| entry.color)
                .collect();
            if day == picked && day != today {
                column.put(part("picked", rect, Look::Tile { lit: true }));
            }
            column.put(named(format!("day {at}"), name.clone(), rect, look));
            dots(column, at, (x + disc / 2.0, y + 2.45 * rem), wide, &on);
            let name = match on.len() {
                0 => name,
                1 => format!("{name}, 1 event"),
                count => format!("{name}, {count} events"),
            };
            let role = Role::Choice(day == picked);
            let act = Act::Day(day.number());
            let whole = Rect::new(rect.x, rect.y, disc, row - 0.1 * rem);
            let mut press = lay::press(&format!("on {at}"), whole, whole, rem, name, role, act);
            if let Look::Press { radius, .. } = &mut press.look {
                *radius = disc / 2.0;
            }
            column.put(press);
        }
    }
}

/// A dot for each event, around `middle`, as many as there's room for in this width. If they aren't all, a `+` says so.
fn dots(column: &mut Column, day: i64, (middle, y): (f32, f32), wide: f32, on: &[u8]) {
    let rem = column.rem;
    let (size, gap) = (0.34 * rem, 0.14 * rem);
    let fits = ((wide - 0.4 * rem + gap) / (size + gap))
        .floor()
        .clamp(1.0, 6.0) as usize;
    let more = on.len() > fits;
    let shown = if more { fits - 1 } else { on.len() };
    let places = shown + usize::from(more);
    let mut x = middle - (places as f32 * (size + gap) - gap) / 2.0;
    for (at, color) in on.iter().take(shown).enumerate() {
        let look = Look::Dot {
            color: *color,
            chosen: false,
        };
        let rect = Rect::new(x, y, size, size);
        column.put(part(&format!("dot {day} {at}"), rect, look));
        x += size + gap;
    }
    if more {
        let rect = Rect::new(x - size / 2.0, y - size, 2.0 * size, 3.0 * size);
        let look = aligned(text("+", SMALL * rem, Ink::Quiet), true, 0.5);
        column.put(part(&format!("more {day}"), rect, look));
    }
}

/// How many events of a day there's room for.
const EVENTS: usize = 12;

/// A line of the list: when and what. A heading is only what.
enum Line {
    Heading(String),
    Event(String, Entry),
    Said(String, Ink),
    /// One of one's own that was just deleted.
    Deleted(String),
}

/// What's on that day.
fn day_lines(day: Day, words: &impl Words, agenda: &Agenda) -> Vec<Line> {
    let all = agenda.entries.iter().filter(|entry| entry.is_on(day));
    let all: Vec<_> = all.collect();
    let midnight = day.number() * 86_400;
    let time = |at: i64| words.time((at.rem_euclid(86_400) / 60) as u16);
    // The last line says how many more there are, if one isn't enough for the rest.
    let shown = if all.len() > EVENTS {
        EVENTS - 1
    } else {
        EVENTS
    };
    let say = |entry: &&Entry| {
        let (begins, ends) = (entry.start >= midnight, entry.end <= midnight + 86_400);
        let when = match (entry.whole_day, begins, ends) {
            (true, ..) | (_, false, false) => "All day".to_owned(),
            (_, true, _) => time(entry.start),
            (_, false, true) => format!("To {}", time(entry.end)),
        };
        Line::Event(when, (*entry).clone())
    };
    let mut lines: Vec<_> = all.iter().take(shown).map(say).collect();
    if all.len() > shown {
        let more = format!("and {} more", all.len() - shown);
        lines.push(Line::Said(more, Ink::Quiet));
    }
    lines
}

/// The events of one day under its date, and after today's also tomorrow's.
fn list(column: &mut Column, day: Day, today: Day, words: &impl Words, agenda: &Agenda) {
    let rem = column.rem;
    let mut lines = vec![Line::Heading(if day == today {
        "Today".into()
    } else {
        words.date(day)
    })];
    let of_day = day_lines(day, words, agenda);
    if of_day.is_empty() {
        let nothing = match (agenda.known, agenda.trouble) {
            (false, _) => "Reading your calendars…",
            (true, Some(_)) => "Nothing known for this day",
            (true, None) => "Nothing on this day",
        };
        lines.push(Line::Said(nothing.into(), Ink::Quiet));
    }
    lines.extend(of_day);
    if day == today {
        let next = day_lines(day.plus(1), words, agenda);
        if !next.is_empty() {
            lines.push(Line::Heading("Tomorrow".into()));
            lines.extend(next);
        }
    }
    if let Some(trouble) = agenda.trouble {
        lines.push(Line::Said(trouble.into(), Ink::Alert));
    }
    let gone = agenda.own.and_then(|(desk, _)| desk.gone.as_ref());
    if let Some(gone) = gone {
        lines.push(Line::Deleted(format!("Deleted: {}", gone.title)));
    }
    const ROW: f32 = 1.6;
    let tile = column.tile((ROW * lines.len() as f32 + 1.0) * rem, NEAR);
    column.put(part("events", tile, Look::Tile { lit: false }));
    let (x, wide) = (tile.x + PAD * rem, tile.width - 2.0 * PAD * rem);
    let (mut events, mut headings) = (0, 0);
    // At the right of a line, as high as most of it.
    let button =
        |column: &mut Column, id: &str, line: Rect, width: f32, say: [&str; 2], does: Do| {
            let [label, name] = say;
            let rect = Rect::new(line.end() - width, line.y, width, 1.5 * rem);
            let look = Look::Button {
                sign: Some(if does == Do::UndoEvent {
                    Sign::Restart
                } else {
                    Sign::Add
                }),
                label: label.into(),
                lit: Some(Ink::Accent),
            };
            column.put(Part {
                name: name.into(),
                role: Role::Button,
                act: Some(Act::Home(does)),
                ..part(id, rect, look)
            });
        };
    for (at, line) in lines.into_iter().enumerate() {
        let mut rect = Rect::new(x, tile.y + (0.5 + ROW * at as f32) * rem, wide, ROW * rem);
        let (id, name, rect, look) = match line {
            Line::Heading(title) => {
                headings += 1;
                // Events are added to the day at the top.
                if headings == 1 && agenda.own.is_some() {
                    let width = 5.6 * rem;
                    let add = ["Event", "Add an event"];
                    button(
                        column,
                        "add event",
                        rect,
                        width,
                        add,
                        Do::NewEvent(day.number()),
                    );
                    rect.width -= width + 0.3 * rem;
                }
                let look = lay::bold(&title, SMALL * rem, Ink::Quiet);
                (format!("events of {headings}"), title, rect, look)
            }
            Line::Said(said, ink) => {
                events += 1;
                let look = text(&said, SMALL * rem, ink);
                (format!("event {events}"), said, rect, look)
            }
            Line::Deleted(said) => {
                let width = 5.2 * rem;
                let undo = ["Undo", "Undo deleting the event"];
                button(column, "event undo", rect, width, undo, Do::UndoEvent);
                rect.width -= width + 0.3 * rem;
                let look = text(&said, SMALL * rem, Ink::Quiet);
                ("event deleted".into(), said, rect, look)
            }
            Line::Event(when, entry) => {
                events += 1;
                let id = format!("event {events}");
                let name = format!("{when} {}", entry.title);
                let size = 0.5 * rem;
                let dot = Rect::new(x, rect.y + (rect.height - size) / 2.0, size, size);
                let look = Look::Dot {
                    color: entry.color,
                    chosen: false,
                };
                column.put(part(&format!("{id} dot"), dot, look));
                let (before, left) = (size + 0.45 * rem, 6.2 * rem);
                let place = Rect::new(x + before, rect.y, left - before - 0.3 * rem, rect.height);
                let look = text(&when, SMALL * rem, Ink::Quiet);
                column.put(part(&format!("{id} time"), place, look));
                if entry.own != 0 && agenda.own.is_some() {
                    let whole = Rect::new(x - 0.3 * rem, rect.y, wide + 0.6 * rem, rect.height);
                    let edit = format!("Edit {name}");
                    let act = Act::Home(Do::OpenEvent(entry.own));
                    let open = format!("{id} open");
                    let mut press = lay::press(&open, whole, whole, rem, edit, Role::Button, act);
                    if let Look::Press { radius, .. } = &mut press.look {
                        *radius = 0.6 * rem;
                    }
                    column.put(press);
                }
                let rect = Rect::new(x + left, rect.y, wide - left, rect.height);
                let look = text(&entry.title, SMALL * rem, Ink::Text);
                (id, name, rect, look)
            }
        };
        column.put(Part {
            name,
            role: Role::Text,
            ..part(&id, rect, look)
        });
    }
}

/// Where an event is made or changed, in the place of the list.
fn editor(column: &mut Column, words: &impl Words, desk: &Desk, state: &State, draft: &Draft) {
    let rem = column.rem;
    let (field, chip, swatch, button) = (2.3 * rem, 1.9 * rem, 1.7 * rem, 2.0 * rem);
    let (pad, apart) = (PAD * rem, 0.6 * rem);
    let high = 2.0 * pad + 1.5 * rem + field * 2.0 + chip + swatch + button + 4.0 * apart;
    let tile = column.tile(high, NEAR);
    column.put(part("events", tile, Look::Tile { lit: false }));
    let (x, wide) = (tile.x + pad, tile.width - 2.0 * pad);
    let mut y = tile.y + pad;
    let new = draft.id == 0;
    let said = format!(
        "{} on {}",
        if new { "New event" } else { "Event" },
        words.date(Day::from_number(draft.day))
    );
    column.put(Part {
        name: said.clone(),
        role: Role::Text,
        ..part(
            "event heading",
            Rect::new(x, y, wide, 1.3 * rem),
            lay::bold(&said, SMALL * rem, Ink::Quiet),
        )
    });
    y += 1.5 * rem;
    let line = |column: &mut Column, id: &str, rect, which, name: &str, hint: &str, wrong| {
        let text = desk.text(which, state);
        column.put(Part {
            name: name.into(),
            role: Role::Edit(text.clone()),
            act: Some(Act::Home(Do::Type(which))),
            ..part(
                id,
                rect,
                Look::Field {
                    text,
                    hint: hint.into(),
                    size: rem,
                    caret: desk.caret(which),
                    wrong,
                },
            )
        });
    };
    let rect = Rect::new(x, y, wide, field);
    let which = Which::EventTitle;
    line(column, "event title", rect, which, "Title", "Title", false);
    y += field + apart;
    let time = Rect::new(x, y, 7.0 * rem, field);
    let which = Which::EventTime;
    let name = "Time, empty for all day";
    line(
        column,
        "event time",
        time,
        which,
        name,
        "All day",
        draft.wrong,
    );
    let (said, ink) = if draft.wrong {
        ("Like 9:30 or 2 pm", Ink::Alert)
    } else {
        ("Empty for all day", Ink::Quiet)
    };
    let beside = Rect::new(time.end() + apart, y, wide - time.width - apart, field);
    column.put(Part {
        name: said.into(),
        role: Role::Text,
        ..part("event time said", beside, text(said, SMALL * rem, ink))
    });
    y += field + apart;
    let gap = 0.35 * rem;
    let width = (wide - 3.0 * gap) / 4.0;
    for (at, repeat) in Repeat::ALL.into_iter().enumerate() {
        let chosen = draft.repeat == repeat;
        let look = Look::Button {
            sign: None,
            label: repeat.name().into(),
            lit: chosen.then_some(Ink::Accent),
        };
        let rect = Rect::new(x + at as f32 * (width + gap), y, width, chip);
        column.put(Part {
            name: repeat.name().into(),
            role: Role::Choice(chosen),
            act: Some(Act::Home(Do::SetRepeat(repeat))),
            ..part(&format!("event repeat {at}"), rect, look)
        });
    }
    y += chip + apart;
    let between = (wide - 8.0 * swatch) / 7.0;
    for (at, name) in (0u8..).zip(own::COLORS) {
        let chosen = draft.color == at;
        let look = Look::Dot { color: at, chosen };
        let left = x + f32::from(at) * (swatch + between);
        column.put(Part {
            name: name.into(),
            role: Role::Choice(chosen),
            act: Some(Act::Home(Do::SetColor(at))),
            ..part(
                &format!("event color {at}"),
                Rect::new(left, y, swatch, swatch),
                look,
            )
        });
    }
    y += swatch + apart;
    let width = 5.4 * rem;
    let end = x + wide;
    let mut put = |id: &str, left: f32, label: &str, name: &str, does, lit| {
        let look = Look::Button {
            sign: None,
            label: label.into(),
            lit,
        };
        column.put(Part {
            name: name.into(),
            role: Role::Button,
            act: Some(Act::Home(does)),
            ..part(id, Rect::new(left, y, width, button), look)
        });
    };
    if !new {
        let name = match draft.repeat {
            Repeat::Never => "Delete the event",
            _ => "Delete every time of the event",
        };
        put(
            "event delete",
            x,
            "Delete",
            name,
            Do::DeleteEvent,
            Some(Ink::Alert),
        );
    }
    let cancel = end - 2.0 * width - gap;
    put(
        "event cancel",
        cancel,
        "Cancel",
        "Cancel",
        Do::CancelEvent,
        None,
    );
    let accent = Some(Ink::Accent);
    put(
        "event save",
        end - width,
        "Save",
        "Save the event",
        Do::SaveEvent,
        accent,
    );
}

/// What a key does here, by the number Windows has for it, whatever has the focus: the arrows to the sides and the page keys
/// go through the months, up and down through the years, and Home comes back.
pub fn key(key: u16) -> Option<Act> {
    Some(match key {
        0x21 | 0x25 => Act::Month(-1),
        0x22 | 0x27 => Act::Month(1),
        0x26 => Act::Month(-12),
        0x28 => Act::Month(12),
        0x24 => Act::Today,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn weekends_are_where_people_are_and_keys_turn_months() {
        let weekend = |region| {
            (0..7)
                .filter(|day| is_weekend(region, *day))
                .collect::<Vec<u8>>()
        };
        assert_eq!(weekend("en-US"), [5, 6]);
        assert_eq!(weekend("ar-SA"), [4, 5]);
        assert_eq!(weekend("hi-IN"), [6]);
        assert_eq!(weekend("zh-Hans-CN"), [5, 6]);
        assert_eq!(key(0x25), Some(Act::Month(-1)));
        assert_eq!(key(0x22), Some(Act::Month(1)));
        assert_eq!(key(0x28), Some(Act::Month(12)));
        assert_eq!(key(0x24), Some(Act::Today));
        assert_eq!(key(0x09), None);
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
        assert_eq!(press.act, Some(Act::Day(today.number() + 2)));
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
}
