//! The time with the date, what runs or begins soon beside it, and signs of who listens or looks. Its flyout is the Home panel:
//! the calendar with one's own events, the to-do list, what others have a card of, timers and focus.

pub mod agenda;
pub mod calendar;
pub mod command;
pub mod diary;
pub mod does;
pub mod events;
pub mod home;
pub mod kept;
pub mod used;

use calendar::{Calendar, FirstDay};
use diary::Diary;
use does::{Does, finish};
use home::{
    Desk, Do, Home,Key, Now, Phase, Pill as Runs, Run, State, Which, desk,
    sheet::{Shown, row_of, todo_of},
    time,
};
use kept::Kept;
use quartz_widget::{
    Combo, Day, Done, Drain, Face, Host, Input, Keeps, Line, News, Nudge, Pill, Rect, Room, Symbol, Widget, field,
    flyout::{Part, Role, Sheet},
    json::{self, Map, Value, json},
    lay,
    private::{
        calendar::{Hours, Region, today},
        capture::{seen, turned},
        chime::{self, Chime},
        clock,
    },
};
use std::time::{Duration, Instant};
use used::{Used, Users};

/// Set by this much, the clock was set, and didn't only go a little wrong.
const SET: i64 = 2000;
/// What ended or began longer ago than this makes no sound, in seconds.
const FRESH: i64 = 60;
/// How long until the file is tried again that couldn't be written.
const AGAIN: i64 = 3000;

/// Keys as Windows numbers them.
mod keys {
    pub const UP: u16 = 0x26;
    pub const DOWN: u16 = 0x28;
    pub const DELETE: u16 = 0x2e;
    pub const Z: u16 = 0x5a;
}

/// Its settings, but for the panel's.
#[derive(Default)]
struct Like {
    hours: Hours,
    seconds: bool,
    date: Keeps,
    dots: [bool; 2],
    first_day: FirstDay,
    weeks: bool,
    calendars: String,
}

/// What the calendar goes by, while it's there.
struct Dates {
    today: Day,
    region: Region,
    view: Calendar,
}

pub struct Clock {
    host: Host,
    /// What its settings were read from.
    options: Value,
    like: Like,
    home: Home,
    /// The size of the font.
    rem: f32,
    on_bar: bool,
    dates: Option<Dates>,
    /// Whether the panel is there, and not only about to be.
    open: bool,
    kept: Kept,
    pub state: State,
    pub desk: Desk,
    diary: Diary,
    used: Used,
    line: Line,
    /// When something else is to be seen or done.
    next: Option<Instant>,
    /// The one of the pill that someone turned to.
    turned: Option<Key>,
    /// The time and how long the PC was on when that was looked at last.
    looked: Option<(i64, i64)>,
    /// Whether the sound of something that ended is going on.
    ringing: bool,
    /// What would have sounded in a test, and until when the calendars were looked at for that.
    sounded: Vec<Chime>,
    heard: Option<i64>,
    /// What was copied goes away once it's in the clipboard.
    cuts: bool,
}

pub fn make(host: Host) -> Clock {
    let (kept, state) = Kept::start(host.kept_at(), clock::unix_ms(), &|text| host.log(text));
    let mut clock = Clock {
        host,
        options: Value::Null,
        like: Like::default(),
        home: Home::default(),
        rem: 14.0,
        on_bar: false,
        dates: None,
        open: false,
        kept,
        state,
        desk: Desk::default(),
        diary: Diary::default(),
        used: Used::default(),
        line: Line::default(),
        next: None,
        turned: None,
        looked: None,
        ringing: false,
        sounded: Vec::new(),
        heard: None,
        cuts: false,
    };
    clock.go_on();
    clock
}

/// Today. For tests, `QUARTZ_TODAY` has another date like `2026-12-27`, or names a file that holds one, which can be changed.
fn date() -> Day {
    let given = std::env::var("QUARTZ_TODAY").ok().and_then(|given| {
        let held = std::fs::read_to_string(&given);
        Day::parse(held.as_deref().unwrap_or(&given))
    });
    given.unwrap_or_else(today)
}

fn now() -> Now {
    let (day, midnight) = clock::today();
    Now { at: clock::unix_ms(), day, midnight }
}

/// The settings under a name they had before, by what comes after it.
fn under(options: &Value, name: &str) -> Value {
    let all = options.as_object().into_iter().flatten();
    let own = all.filter_map(|(key, value)| Some((key.strip_prefix(name)?.to_owned(), value.clone())));
    Value::Object(own.collect::<Map<_, _>>())
}

/// The line that this part is, to type in.
fn which_of(part: &Part) -> Option<Which> {
    match (&part.role, Does::of(part)?) {
        (Role::Edit(_), Does::Home(Do::Type(which))) => Some(which),
        _ => None,
    }
}

fn typed_in(does: &str) -> Option<Which> {
    match Does::read(does)? {
        Does::Home(Do::Type(which)) => Some(which),
        _ => None,
    }
}

/// The part where that's typed.
fn field_of(which: Which) -> String {
    match which {
        Which::Time => "timer time".into(),
        Which::Name => "timer name".into(),
        Which::Add => "list add".into(),
        Which::Todo(id) => row_of(id),
        Which::EventTitle => "event title".into(),
        Which::EventTime => "event time".into(),
    }
}

/// Whether a part of the panel has something on it that only its owner should read.
pub fn is_own(id: &str) -> bool {
    let timer = id.strip_prefix("timer ").and_then(|id| id.split(' ').next());
    id.starts_with("todo ") || id == "list deleted" || timer.is_some_and(|id| id.parse::<u64>().is_ok())
}

/// What runs, for the bar.
pub fn pill(runs: Runs, phase: Option<Phase>) -> Pill {
    let (key, symbol) = match runs.key {
        Key::Focus => ("focus".into(), if phase == Some(Phase::Work) { Symbol::Target } else { Symbol::Cup }),
        Key::Timer(id) => (format!("timer {id}"), Symbol::Timer),
        Key::Event(start) => (format!("event {start}"), Symbol::Clock),
    };
    Pill {
        key,
        symbol: if runs.paused { Symbol::Pause } else { symbol },
        title: runs.title,
        left: runs.left,
        widest: runs.widest,
        share: runs.share,
        paused: runs.paused,
        lit: runs.lit,
    }
}

impl Clock {
    fn save(&mut self) {
        let host = &self.host;
        self.kept.save(&mut self.state, clock::unix_ms(), &|text| host.log(text));
    }

    /// Ends what's over by now.
    fn look(&mut self) {
        let (now, up) = (now(), clock::uptime());
        let mut changed = false;
        if let Some((then, before)) = self.looked.replace((now.at, up)) {
            let by = (now.at - then) - (up - before);
            if by.abs() > SET && self.state.next_end().is_some() {
                self.state.shift(by);
                changed = true;
            }
        }
        let ends = self.state.look(now, &self.home);
        changed |= !ends.is_empty();
        // Not for what ended while the PC slept, or before the bar was started.
        if ends.iter().any(|end| now.at - end.at < FRESH * 1000) {
            self.ring();
        }
        if changed || self.kept.behind {
            self.save();
        }
    }

    /// Until what ended is seen or dismissed. In a test it's only written down.
    fn ring(&mut self) {
        if !self.home.sound {
            return;
        }
        self.ringing = true;
        if self.host.is_real() {
            chime::ring(Chime::Ended);
        } else {
            self.sounded.push(Chime::Ended);
        }
    }

    /// Ends that once there's nothing left to ring for, or nobody could dismiss it.
    fn hush(&mut self) {
        let wanted = self.home.sound && self.state.is_lit() && (self.on_bar || self.open);
        if self.ringing && !wanted {
            self.ringing = false;
            if self.host.is_real() {
                chime::stop();
            }
        }
    }

    /// In a test it's only written down.
    fn sound(&mut self, chime: Chime) {
        if !self.home.sound {
            return;
        }
        if self.host.is_real() {
            chime::play(chime);
        } else {
            self.sounded.push(chime);
        }
    }

    /// How the time of what's on the pill runs out. Nothing once it has.
    fn drain(&self, key: Key) -> Option<Drain> {
        let (run, length) = match key {
            Key::Focus => self.state.focus.map(|focus| (focus.run, focus.length))?,
            Key::Timer(id) => self.state.timer(id).map(|timer| (timer.run, timer.length))?,
            Key::Event(_) => return None,
        };
        match run {
            Run::Ends(end) => Some(Drain::Until { end, length }),
            Run::Left(left) => Some(Drain::Still(1.0 - left as f32 / length.max(1) as f32)),
            Run::Ended(_) => None,
        }
    }

    /// Puts on the bar what there is now, and works out when that's something else.
    fn go_on(&mut self) {
        self.hush();
        let now = clock::unix_ms();
        let shown = self.on_bar || self.open;
        // What's on today and tomorrow, and what the clock here shows.
        let here = clock::here(now.div_euclid(1000));
        let today = Day::from_number(here.div_euclid(86_400));
        let days = [today, today.plus(1)];
        let events = self.home.events.then(|| self.diary.events(&self.state.events, days)).flatten();
        if let Some(all) = &events {
            let since = self.heard.replace(here).unwrap_or(here).max(here - FRESH);
            // It would end the ringing.
            if events::begins(all, since, here) && !self.ringing {
                self.sound(Chime::Begins);
            }
        }
        // What someone started goes first.
        let runs = self.state.pill(now, self.turned).or_else(|| {
            let (entry, minutes) = events::soon(events.as_ref()?, here)?;
            Some(Runs::event(entry.start, &entry.title, minutes))
        });
        // Without it a timer or a round is only said once it's over. Events are another matter.
        let said = runs.as_ref().is_some_and(|runs| {
            self.home.pill || runs.lit || matches!(runs.key, Key::Event(_))
        });
        let second = match &runs {
            _ if self.open => self.state.next_second(now, None),
            Some(runs) if self.on_bar && said => self.state.next_second(now, Some(runs.key)),
            _ => None,
        };
        let soon = events.and_then(|all| events::changes(&all, here)).map(|wait| now + wait * 1000);
        let again = self.kept.behind.then_some(now + AGAIN);
        let next = [self.state.next_end(), second, again, soon].into_iter().flatten().min();
        // A moment more, as it would be too early otherwise.
        let next = next.map(|at| Duration::from_millis((at - now).max(0) as u64 + 5));
        let minute = shown.then(|| clock::until_next(self.like.seconds));
        self.next = next.into_iter().chain(minute).min().and_then(|wait| Instant::now().checked_add(wait));

        let [time, date] = clock::text(self.like.seconds, self.like.hours);
        let uses = match self.home.capture {
            true => seen(&self.used.users, &self.home.capture_quiet),
            false => [false; 2],
        };
        let signs = [Symbol::Microphone, Symbol::Camera].into_iter().zip(uses);
        let phase = self.state.focus.map(|focus| focus.phase);
        let drain = runs.as_ref().filter(|_| self.home.border);
        let drain = drain.and_then(|runs| self.drain(runs.key));
        self.line = Line {
            drain,
            long: format!("{time} - {date}"),
            short: time,
            keeps: self.like.date,
            dots: self.like.dots,
            signs: signs.filter_map(|(sign, on)| on.then_some(sign)).collect(),
            pill: runs.filter(|_| said).map(|runs| pill(runs, phase)),
        };
        // The clock can be set to another day, and the time zone be another.
        if let Some(dates) = &mut self.dates {
            dates.today = self::date();
        }
    }

    fn typing(&self) -> Option<Which> {
        self.desk.typing.as_ref().map(|(which, _)| *which)
    }

    fn act(&mut self, does: Do) -> Done {
        self.look();
        if self.desk.act(does, &mut self.state, now(), &self.home).changed {
            self.save();
        }
        // The keyboard stays with what's typed.
        match does {
            Do::Type(which) => Done::GoTo(field_of(which)),
            Do::NewEvent(_) => Done::GoTo(field_of(Which::EventTitle)),
            // It's there to be read first, whatever was typed before.
            Do::OpenEvent(_) => {
                if self.desk.finish(&mut self.state) {
                    self.save();
                }
                Done::GoTo(field_of(Which::EventTitle))
            }
            _ => Done::Nothing,
        }
    }

    fn begin(&mut self, which: Which) -> Done {
        match self.typing() == Some(which) {
            true => Done::Redraw,
            false => self.act(Do::Type(which)),
        }
    }

    fn click(&mut self, does: Does) -> Done {
        match does {
            Does::Home(does) => return self.act(does),
            Does::Quiet(file) => {
                let user = self.used.users.iter().find(|user| user.file == file);
                let quiet = user.map(|user| turned(user, &self.home.capture_quiet));
                return quiet.map_or(Done::Nothing, |quiet| Done::Set("home.captureQuiet".into(), quiet.into()));
            }
            Does::Month(months) => self.turn(months),
            Does::Today => self.turn(0),
            Does::Day(number) => {
                if let Some(dates) = &mut self.dates {
                    dates.view.pick(Day::from_number(number));
                }
                // One in the editor goes to that day.
                return self.act(Do::MoveEvent(number));
            }
        }
        Done::Nothing
    }

    fn turn(&mut self, months: i32) {
        if let Some(dates) = &mut self.dates {
            match months {
                0 => dates.view.back(),
                months => dates.view.turn(months, dates.today),
            }
        }
    }

    fn press(&mut self, combo: Combo, on: Option<&Part>) -> Done {
        self.cuts = false;
        let Some(which) = self.typing() else {
            let row = on.and_then(|part| todo_of(&part.id));
            return match (combo.key, row) {
                (keys::DELETE, Some(row)) => self.act(Do::Delete(row)),
                (keys::Z, _) if combo.ctrl => self.act(Do::Undo),
                _ => Done::Pass,
            };
        };
        if let (keys::UP | keys::DOWN, Which::Time, false) = (combo.key, which, combo.ctrl) {
            self.desk.step(combo.key == keys::UP, &self.state);
            return Done::Redraw;
        }
        // Without one it types something, or nothing.
        let Some(key) = field::key(combo) else {
            return Done::Nothing;
        };
        let done = self.desk.key(key, &mut self.state, now());
        if done.changed {
            self.save();
        }
        if key == field::Key::Tab {
            return Done::Pass;
        }
        if done.pastes {
            return Done::Paste;
        }
        match &self.desk.typing {
            Some((_, field)) if done.copies => {
                self.cuts = key == field::Key::Cut;
                Done::Copy(field.selected().into())
            }
            _ => Done::Redraw,
        }
    }

    fn write(&mut self, text: &str, on: Option<&Part>, all: bool) -> Done {
        let mut done = Done::Redraw;
        if self.typing().is_none() || all {
            let Some(which) = on.and_then(which_of) else {
                return Done::Pass;
            };
            done = self.begin(which);
        }
        if let Some((_, field)) = self.desk.typing.as_mut().filter(|_| all) {
            field.select_all();
            if text.is_empty() {
                field.remove();
            }
        }
        self.desk.insert(text);
        done
    }

    fn place(&mut self, does: &str, letter: usize, extends: bool, word: bool) -> Done {
        let Some(which) = typed_in(does) else {
            return Done::Nothing;
        };
        let there = self.typing() == Some(which);
        let done = self.begin(which);
        if let Some((_, field)) = &mut self.desk.typing {
            // The time is there to be replaced, so the first click selects it.
            if there || word || which != Which::Time {
                field.place(letter, extends);
            }
            if word {
                field.select_word();
            }
        }
        done
    }

    fn shortcut(&mut self, does: &str) {
        self.look();
        let now = now();
        match does {
            "timer" => {
                let shown = self.state.pill(now.at, self.turned).map(|pill| pill.key);
                let timer = |key: &Key| matches!(key, Key::Timer(_));
                let first = || self.state.pills(now.at).into_iter().map(|pill| pill.key);
                match shown.filter(timer).or_else(|| first().find(timer)) {
                    Some(key) => desk::toggle(&mut self.state, key, now, &self.home),
                    None => {
                        let length = self.state.length();
                        self.state.start(length, "", now.at);
                    }
                }
            }
            "focus" => match self.state.focus.map(|focus| focus.run) {
                Some(Run::Ends(_) | Run::Left(_)) => self.state.stop_focus(now),
                _ => self.state.focus(now, &self.home),
            },
            _ => return,
        }
        self.save();
    }

    /// The middle button on what runs, or on the alert for what ended, which that dismisses.
    fn toggle(&mut self) {
        self.look();
        let now = now();
        if let Some(runs) = self.state.pill(now.at, self.turned) {
            if runs.lit {
                self.state.dismiss(runs.key);
                self.save();
                return;
            }
            desk::toggle(&mut self.state, runs.key, now, &self.home);
            // Paused, it would make room for the next one that runs.
            self.turned = Some(runs.key);
            self.save();
        }
    }

    fn start_timer(&mut self, typed: &str) {
        self.look();
        if let Some((length, name)) = time::read(typed) {
            if self.state.start(length, &name, clock::unix_ms()).is_none() {
                self.host.log("a timer wasn't started, as there are too many");
            }
            self.save();
        }
    }

    fn calendar(&self, rem: f32) -> Sheet {
        let Some(Dates { today, region, view }) = &self.dates else {
            return Sheet::default();
        };
        let style = calendar::Style { rem, first_day: self.like.first_day, week_numbers: self.like.weeks };
        let events = self.diary.events(&self.state.events, view.days(style.first_day, *today, region));
        let agenda = calendar::Agenda {
            entries: events.as_ref().map_or(&[], |all| all),
            known: self.diary.is_known(),
            trouble: self.diary.trouble(),
            own: Some((&self.desk, &self.state)),
        };
        view.sheet(style, *today, region, Some(agenda))
    }

    fn shown<'a>(&'a self, rem: f32, cards: &'a [Sheet]) -> Shown<'a> {
        Shown {
            state: &self.state,
            desk: &self.desk,
            like: &self.home,
            now: now(),
            rem,
            cards,
            capture: &self.used.users,
        }
    }

    /// The calendar with the list under it, which leaves room there beside the rest.
    fn left(&self, rem: f32, cards: &[Sheet]) -> Sheet {
        let calendar = self.calendar(rem);
        match self.shown(rem, cards).list_sheet() {
            Some(list) => lay::together(calendar, list, rem, 0.0),
            None => calendar,
        }
    }

    /// Whether the one that's dragged would go elsewhere now.
    fn carry(&mut self, key: &str, y: f32) -> Done {
        let Some(id) = todo_of(key) else {
            return Done::Nothing;
        };
        if self.desk.finish(&mut self.state) {
            self.save();
        }
        let to = self.shown(self.rem, &[]).place_at(&self.left(self.rem, &[]), id, y);
        let held = Some((id, to));
        if held == self.desk.held {
            return Done::Nothing;
        }
        self.desk.held = held;
        Done::Redraw
    }
}

impl Widget for Clock {
    fn options(&mut self, options: &Value) {
        if *options == self.options {
            return;
        }
        self.options = options.clone();
        let is = |key: &str| options[key] == true;
        let dot = options["dot"].as_str().unwrap_or_default();
        self.like = Like {
            hours: json::from_value(options["use24h"].clone()).unwrap_or_default(),
            seconds: is("showSeconds"),
            date: match &options["fullDate"] {
                Value::Bool(true) => Keeps::Always,
                Value::Bool(false) => Keeps::Never,
                date if date == "preferred" => Keeps::Preferred,
                _ => Keeps::Auto,
            },
            dots: [["before", "both"].contains(&dot), ["after", "both"].contains(&dot)],
            first_day: json::from_value(options["firstDay"].clone()).unwrap_or_default(),
            weeks: is("weekNumbers"),
            calendars: options["calendars"].as_str().unwrap_or_default().into(),
        };
        self.home = json::from_value(under(options, "home.")).unwrap_or_default();
        // All others write the time as this does.
        clock::set_hours(self.like.hours);
        self.go_on();
    }

    fn wanted(&mut self, on_bar: bool, open: bool) {
        let other = on_bar != self.on_bar || open != self.dates.is_some();
        self.on_bar = on_bar;
        if !open {
            self.dates = None;
        } else if self.dates.is_none() {
            let (today, region) = (date(), Region::read(self.like.hours));
            self.dates = Some(Dates { today, region, view: Calendar::default() });
        }
        self.used.look(self.home.capture, on_bar, &self.host);
        let events = self.home.events && on_bar;
        if self.diary.look(&self.like.calendars, open, events, &self.host) | other {
            self.go_on();
        }
    }

    fn shown_at(&mut self, rem: f32, _scale: f32) {
        self.rem = rem;
    }

    fn told(&mut self, news: News) {
        match news.downcast::<Users>() {
            Ok(users) => self.used.take(users.0),
            Err(news) => {
                if let Ok(agenda) = news.downcast::<agenda::Agenda>() {
                    self.diary.take(*agenda);
                }
            }
        }
        self.go_on();
    }

    fn due(&self) -> Option<u32> {
        let wait = self.next?.saturating_duration_since(Instant::now());
        // One that's a little early would only have to wait again.
        Some(wait.as_micros().div_ceil(1000).min(i32::MAX as u128) as u32)
    }

    fn types(&self) -> bool {
        self.desk.is_typing()
    }

    fn is_private(&self, part: &str) -> bool {
        is_own(part) || self.host.is_real() && part.starts_with("event ")
    }

    fn cards(&self) -> bool {
        self.home.player
    }

    fn wheels(&self) -> bool {
        self.state.pills(clock::unix_ms()).len() > 1
    }

    fn face(&self) -> Option<Face> {
        Some(Face::Line(Box::new(self.line.clone())))
    }

    fn ready(&self) -> bool {
        self.dates.is_some()
    }

    /// The calendar with the list, and beside them the rest, or under it on a narrow monitor.
    fn sheet_on(&self, room: Room) -> Sheet {
        let left = self.left(room.rem, room.cards);
        let mut sheet = match self.shown(room.rem, room.cards).sheet() {
            Some(rest) => lay::together(left, rest, room.rem, room.width),
            None => left,
        };
        let month = sheet.find("month").map(|month| month.rect);
        sheet.pages = month.map(|month| Rect::new(0.0, 0.0, month.end(), month.bottom()));
        finish(&mut sheet);
        sheet
    }

    fn input(&mut self, input: Input) -> Done {
        let done = match input {
            Input::Seen => {
                let opened = !std::mem::replace(&mut self.open, true);
                let news = self.state.is_lit();
                if news {
                    self.state.see();
                    self.save();
                }
                if !opened && !news {
                    return Done::Nothing;
                }
                if news { Done::Redraw } else { Done::Nothing }
            }
            Input::Closed => {
                self.open = false;
                let changed = self.desk.leave(&mut self.state);
                if self.state.tidy() | changed {
                    self.save();
                }
                Done::Nothing
            }
            Input::Middle => {
                self.toggle();
                Done::Nothing
            }
            Input::Wheel(steps) => {
                let to = self.state.turn(clock::unix_ms(), self.turned, -steps);
                self.turned = to.or(self.turned);
                Done::Nothing
            }
            Input::Key(does) => {
                self.shortcut(does);
                Done::Nothing
            }
            Input::Act { does, middle: false } => Does::read(does).map_or(Done::Nothing, |does| self.click(does)),
            Input::Page(by) => {
                self.turn(by);
                Done::Nothing
            }
            Input::Roll { on, steps } if on.id == "timer time" => {
                for _ in 0..steps.unsigned_abs().min(20) {
                    self.desk.step(steps > 0, &self.state);
                }
                Done::Redraw
            }
            Input::Roll { .. } => Done::Pass,
            Input::Press { combo, on } => self.press(combo, on),
            Input::Letters { text, on, all } => self.write(text, on, all),
            Input::Place { does, letter, extends } => self.place(does, letter, extends, false),
            Input::Word { does, letter } => self.place(does, letter, false, true),
            Input::Beside => {
                if self.desk.finish(&mut self.state) {
                    self.save();
                }
                Done::Redraw
            }
            Input::Copied => {
                if let Some((_, field)) = self.desk.typing.as_mut().filter(|_| self.cuts) {
                    field.remove();
                }
                self.cuts = false;
                Done::Redraw
            }
            Input::Carry { key, at } => return self.carry(key, at.1),
            Input::Drop { stays } => {
                if self.desk.drop_held(stays, &mut self.state) {
                    self.save();
                }
                Done::Redraw
            }
            Input::Nudge { key, way } => {
                let down = way == Nudge::Unpin;
                match todo_of(key).filter(|_| down || way == Nudge::Pin) {
                    Some(id) if self.state.nudge(id, down) => {
                        self.save();
                        Done::GoTo(row_of(id))
                    }
                    _ => Done::Nothing,
                }
            }
            Input::Due | Input::TimeChanged => {
                self.look();
                Done::Nothing
            }
            Input::Woke => {
                self.look();
                self.diary.woke();
                Done::Nothing
            }
            Input::Kept => {
                let host = &self.host;
                if self.kept.look(&mut self.state, clock::unix_ms(), &|text| host.log(text)) {
                    self.look();
                    if self.kept.differs(&self.state) {
                        self.save();
                    }
                }
                Done::Nothing
            }
            Input::Command(typed) => {
                self.start_timer(typed);
                Done::Nothing
            }
            _ => return Done::Nothing,
        };
        self.go_on();
        done
    }

    /// Only numbers, as the rest is its owner's.
    fn status(&self) -> Value {
        let (state, desk) = (&self.state, &self.desk);
        let runs = |wanted: fn(&Run) -> bool| state.timers.iter().filter(|timer| wanted(&timer.run)).count();
        json!({
            "timers": state.timers.len(),
            "running": runs(|run| matches!(run, Run::Ends(_))),
            "ended": runs(|run| matches!(run, Run::Ended(_))),
            "focus": state.focus.map(|focus| focus.phase),
            "todos": state.open().count(),
            "events": state.events.len(),
            "editing": desk.draft.is_some(),
            "done": state.done().count(),
            "lit": state.is_lit(),
            "typing": desk.is_typing(),
            "typed": desk.typing.as_ref().map(|(_, field)| field.text.chars().count()),
            "caret": desk.typing.as_ref().map(|(_, field)| [field.caret, field.anchor]),
            "held": desk.held.map(|(_, to)| to),
            "ringing": self.ringing,
            "sounded": self.sounded.iter().map(|chime| format!("{chime:?}")).collect::<Vec<_>>(),
        })
    }
}
