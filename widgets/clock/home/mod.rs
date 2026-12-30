//! Timers, focus rounds and the to-do list. What runs is kept as the moment it ends, so it's right after sleep and after a
//! restart. Nothing here looks at the clock: whoever asks says what time it is.

pub mod desk;
pub mod own;
pub mod pill;
pub mod sheet;
pub mod store;
pub mod time;
pub mod todo;

pub use desk::{Desk, Do, Which};
pub use own::{Own, Repeat};
pub use pill::{Key, Pill};
pub use todo::Todo;

use serde::{Deserialize, Serialize};
use time::{LONGEST, MINUTE, SECOND, SHORTEST};

/// What time it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Now {
    /// In milliseconds since 1970, by UTC.
    pub at: i64,
    /// Today's date as days since 1970, and when it began.
    pub day: i64,
    pub midnight: i64,
}

/// The settings of the panel.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Home {
    pub player: bool,
    /// From the calendars chosen for the clock.
    pub events: bool,
    pub timer: bool,
    pub focus: bool,
    pub todo: bool,
    /// When a timer or a round ends, and when an event begins.
    pub sound: bool,
    /// What runs is said on the bar, and not only once it's over.
    pub pill: bool,
    /// A line around the clock's group that runs down with a timer or a round.
    pub border: bool,
    /// Which programs use the microphone or a camera.
    pub capture: bool,
    /// Names of those that aren't said on the bar, with `;` between.
    pub capture_quiet: String,
    /// All in minutes.
    pub work: f32,
    pub rest: f32,
    pub long_rest: f32,
    /// How many rounds until the long break.
    pub rounds: f32,
    /// Goes on with the next round after a break, without anyone starting it.
    pub keep_going: bool,
}

impl Default for Home {
    fn default() -> Self {
        Self {
            player: true,
            events: true,
            timer: true,
            focus: true,
            todo: true,
            sound: true,
            pill: true,
            border: false,
            capture: true,
            capture_quiet: String::new(),
            work: 25.0,
            rest: 5.0,
            long_rest: 15.0,
            rounds: 4.0,
            keep_going: false,
        }
    }
}

/// How far something is that takes its time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Run {
    Ends(i64),
    /// Paused, with this much left.
    Left(i64),
    /// It ended then.
    Ended(i64),
}

impl Run {
    pub fn left(self, now: i64) -> i64 {
        match self {
            Self::Ends(at) => (at - now).max(0),
            Self::Left(left) => left,
            Self::Ended(_) => 0,
        }
    }

    fn pause(&mut self, now: i64) {
        *self = match *self {
            Self::Ends(_) => Self::Left(self.left(now)),
            Self::Left(left) => Self::Ends(now + left),
            ended => ended,
        };
    }

    fn shift(&mut self, by: i64) {
        if let Self::Ends(at) | Self::Ended(at) = self {
            *at += by;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Timer {
    pub id: u64,
    #[serde(default)]
    pub name: String,
    pub length: i64,
    #[serde(flatten)]
    pub run: Run,
}

impl Timer {
    pub fn title(&self) -> &str {
        if self.name.is_empty() {
            "Timer"
        } else {
            &self.name
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Work,
    Break,
    LongBreak,
}

impl Phase {
    pub fn title(self) -> &'static str {
        match self {
            Self::Work => "Focus",
            Self::Break => "Break",
            Self::LongBreak => "Long break",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Focus {
    pub phase: Phase,
    /// From 1.
    pub round: u32,
    pub length: i64,
    #[serde(flatten)]
    pub run: Run,
    /// Up to when the work of this round is in the day's total.
    #[serde(default)]
    pub since: i64,
}

/// How long was worked on a day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Total {
    pub day: i64,
    pub worked: i64,
    pub rounds: u32,
}

/// Something that ended just now, or while nobody was looking.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct End {
    pub words: String,
    pub at: i64,
}

/// More than anyone needs, so that a key that's held down doesn't fill it.
pub const MOST_TIMERS: usize = 20;
const MOST_EVENTS: usize = 2000;
/// Letters in the name of a timer.
pub const NAME: usize = 60;
/// What ended longer ago than this did so while nobody was looking, and starts nothing.
const LATE: i64 = MINUTE;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct State {
    pub timers: Vec<Timer>,
    pub focus: Option<Focus>,
    /// What part of the focus ended that nobody has seen.
    pub over: Option<(Phase, i64)>,
    pub total: Total,
    pub todos: Vec<Todo>,
    pub events: Vec<Own>,
    /// The length of the last timer, for the next one.
    pub last: i64,
    /// Those that ended and were seen: gone once the panel closes.
    pub seen: Vec<u64>,
}

impl State {
    /// A name for something new that nothing else has.
    fn fresh(&self, now: i64) -> u64 {
        let all = self
            .timers
            .iter()
            .map(|timer| timer.id)
            .chain(self.todos.iter().map(|todo| todo.id))
            .chain(self.events.iter().map(|event| event.id));
        let most = all.max().unwrap_or(0);
        (now.max(1) as u64).max(most.saturating_add(1))
    }

    pub fn length(&self) -> i64 {
        if self.last > 0 { self.last } else { 5 * MINUTE }
    }

    pub fn timer(&self, id: u64) -> Option<&Timer> {
        self.timers.iter().find(|timer| timer.id == id)
    }

    fn timer_mut(&mut self, id: u64) -> Option<&mut Timer> {
        self.timers.iter_mut().find(|timer| timer.id == id)
    }

    /// Keeps an event, in place of the one with its id. Without an id it gets one.
    pub fn keep_event(&mut self, mut event: Own, now: i64) {
        let room = self.events.len() < MOST_EVENTS;
        match self.events.iter_mut().find(|one| one.id == event.id) {
            Some(one) => *one = event,
            None if room => {
                event.id = self.fresh(now);
                self.events.push(event);
            }
            None => {}
        }
    }

    pub fn event(&self, id: u64) -> Option<&Own> {
        self.events.iter().find(|one| one.id == id)
    }

    /// Takes one away, with all the times it repeats, and gives it.
    pub fn delete_event(&mut self, id: u64) -> Option<Own> {
        let at = self.events.iter().position(|one| one.id == id)?;
        Some(self.events.remove(at))
    }

    /// Starts one, and says which. None if there are too many.
    pub fn start(&mut self, length: i64, name: &str, now: i64) -> Option<u64> {
        if self.timers.len() >= MOST_TIMERS {
            return None;
        }
        let (id, length) = (self.fresh(now), length.clamp(SHORTEST, LONGEST));
        let name = name.trim().chars().take(NAME).collect();
        self.last = length;
        self.timers.push(Timer {
            id,
            name,
            length,
            run: Run::Ends(now + length),
        });
        Some(id)
    }

    /// Pauses a timer or goes on with it. One that ended starts again.
    pub fn pause(&mut self, id: u64, now: i64) {
        if let Some(timer) = self.timer_mut(id) {
            match timer.run {
                Run::Ended(_) => timer.run = Run::Ends(now + timer.length),
                _ => timer.run.pause(now),
            }
            self.seen.retain(|seen| *seen != id);
        }
    }

    pub fn a_minute_more(&mut self, id: u64, now: i64) {
        if let Some(timer) = self.timer_mut(id) {
            let left = timer.run.left(now);
            let more = MINUTE.min(LONGEST - left);
            timer.run = match timer.run {
                Run::Ends(at) => Run::Ends(at.max(now) + more),
                Run::Left(left) => Run::Left(left + more),
                Run::Ended(_) => {
                    timer.length = 0;
                    Run::Ends(now + more)
                }
            };
            // As long as it was ahead of it all along.
            timer.length = (timer.length + more).max(left + more).min(LONGEST);
            self.seen.retain(|seen| *seen != id);
        }
    }

    pub fn end(&mut self, id: u64) {
        self.timers.retain(|timer| timer.id != id);
        self.seen.retain(|seen| *seen != id);
    }

    fn begin(&mut self, phase: Phase, round: u32, at: i64, like: &Home) {
        let minutes = match phase {
            Phase::Work => like.work,
            Phase::Break => like.rest,
            Phase::LongBreak => like.long_rest,
        };
        let length = ((f64::from(minutes) * MINUTE as f64) as i64).clamp(SECOND, LONGEST);
        self.focus = Some(Focus {
            phase,
            round,
            length,
            run: Run::Ends(at + length),
            since: at,
        });
    }

    /// Starts to focus, or goes on: with what's paused, or the next round after a break.
    pub fn focus(&mut self, now: Now, like: &Home) {
        match self.focus {
            None => self.begin(Phase::Work, 1, now.at, like),
            Some(Focus {
                run: Run::Ended(_), ..
            }) => self.next(now.at, like),
            Some(Focus {
                run: Run::Left(_), ..
            }) => self.pause_focus(now),
            Some(_) => {}
        }
        self.over = None;
    }

    pub fn pause_focus(&mut self, now: Now) {
        self.count(now);
        if let Some(focus) = &mut self.focus {
            focus.run.pause(now.at);
            focus.since = now.at;
        }
    }

    pub fn stop_focus(&mut self, now: Now) {
        self.count(now);
        (self.focus, self.over) = (None, None);
    }

    /// Straight to what comes after this.
    pub fn skip(&mut self, now: Now, like: &Home) {
        self.count(now);
        self.next(now.at, like);
        self.over = None;
    }

    fn next(&mut self, at: i64, like: &Home) {
        let Some(focus) = self.focus else { return };
        let rounds = (like.rounds as u32).max(1);
        let (phase, round) = match focus.phase {
            Phase::Work if focus.round >= rounds => (Phase::LongBreak, focus.round),
            Phase::Work => (Phase::Break, focus.round),
            Phase::Break => (Phase::Work, focus.round + 1),
            Phase::LongBreak => (Phase::Work, 1),
        };
        self.begin(phase, round, at, like);
    }

    /// The work that isn't in the day's total yet, as far as it was today.
    fn uncounted(&self, now: Now) -> i64 {
        match self.focus {
            Some(Focus {
                phase: Phase::Work,
                run: Run::Ends(at),
                since,
                length,
                ..
            }) => (now.at.min(at) - since.max(now.midnight)).clamp(0, length),
            _ => 0,
        }
    }

    fn count(&mut self, now: Now) {
        let more = self.uncounted(now);
        self.turn_day(now);
        self.total.worked += more;
        if let Some(focus) = &mut self.focus {
            focus.since = now.at;
        }
    }

    fn turn_day(&mut self, now: Now) {
        if self.total.day != now.day {
            self.total = Total {
                day: now.day,
                ..Total::default()
            };
        }
    }

    /// How long was worked today, with what's going on.
    pub fn worked(&self, now: Now) -> i64 {
        let before = if self.total.day == now.day {
            self.total.worked
        } else {
            0
        };
        before + self.uncounted(now)
    }

    /// Whole rounds of work today.
    pub fn rounds(&self, now: Now) -> u32 {
        if self.total.day == now.day {
            self.total.rounds
        } else {
            0
        }
    }

    /// Ends what's over by now, and says what that is, oldest first.
    pub fn look(&mut self, now: Now, like: &Home) -> Vec<End> {
        let mut ends = Vec::new();
        for timer in &mut self.timers {
            if let Run::Ends(at) = timer.run
                && at <= now.at
            {
                timer.run = Run::Ended(at);
                let words = match timer.name.as_str() {
                    "" => format!("The timer of {} is over", time::words(timer.length)),
                    name => format!("{name} is over"),
                };
                ends.push(End { words, at });
            }
        }
        while let Some(Focus {
            phase,
            round,
            run: Run::Ends(at),
            ..
        }) = self.focus
            && at <= now.at
        {
            self.over = Some((phase, at));
            let words = if phase == Phase::Work {
                self.count(now);
                self.total.rounds += u32::from(at >= now.midnight);
                self.next(at, like);
                let next = self.focus.map_or(Phase::Break, |focus| focus.phase);
                format!(
                    "Round {round} is over. Time for a {}",
                    next.title().to_lowercase()
                )
            } else if like.keep_going && now.at - at < LATE {
                self.next(now.at, like);
                "The break is over. The next round has started".into()
            } else {
                if let Some(focus) = &mut self.focus {
                    focus.run = Run::Ended(at);
                }
                "The break is over".into()
            };
            ends.push(End { words, at });
        }
        ends.sort_by_key(|end| end.at);
        ends
    }

    /// When the next one ends, or nothing if nothing runs.
    pub fn next_end(&self) -> Option<i64> {
        let focus = self.focus.map(|focus| focus.run);
        let all = self.timers.iter().map(|timer| timer.run).chain(focus);
        all.filter_map(|run| match run {
            Run::Ends(at) => Some(at),
            _ => None,
        })
        .min()
    }

    /// When a second is over of anything that runs, or of the one of this `key`.
    pub fn next_second(&self, now: i64, key: Option<Key>) -> Option<i64> {
        let focus = self.focus.iter().map(|focus| (Key::Focus, focus.run));
        let all = self
            .timers
            .iter()
            .map(|timer| (Key::Timer(timer.id), timer.run));
        all.chain(focus)
            .filter(|(of, _)| key.is_none_or(|key| key == *of))
            .filter_map(|(_, run)| match run {
                Run::Ends(at) if at > now => Some(at - (time::seconds(at - now) - 1) * SECOND),
                _ => None,
            })
            .min()
    }

    /// The clock was set, and says `by` more than it would have. What runs still takes as long as it did.
    pub fn shift(&mut self, by: i64) {
        self.timers.iter_mut().for_each(|timer| timer.run.shift(by));
        if let Some(focus) = &mut self.focus {
            focus.run.shift(by);
            focus.since += by;
        }
    }

    /// Whether something ended that nobody has seen.
    pub fn is_lit(&self) -> bool {
        let ended =
            |timer: &Timer| matches!(timer.run, Run::Ended(_)) && !self.seen.contains(&timer.id);
        self.over.is_some() || self.timers.iter().any(ended)
    }

    /// Someone has the panel in front of them. True if that's news.
    pub fn see(&mut self) -> bool {
        let lit = self.is_lit();
        let ended = self
            .timers
            .iter()
            .filter(|timer| matches!(timer.run, Run::Ended(_)));
        self.seen = ended.map(|timer| timer.id).collect();
        self.over = None;
        lit
    }

    /// The alert for this one isn't wanted: a timer goes, and focus is only no longer lit.
    pub fn dismiss(&mut self, key: Key) {
        match key {
            Key::Timer(id) => self.timers.retain(|timer| timer.id != id),
            Key::Focus => self.over = None,
            Key::Event(_) => {}
        }
    }

    /// The panel closed: what was seen to have ended goes. True if there was any.
    pub fn tidy(&mut self) -> bool {
        let seen = std::mem::take(&mut self.seen);
        let before = self.timers.len();
        self.timers.retain(|timer| !seen.contains(&timer.id));
        self.timers.len() != before
    }
}

