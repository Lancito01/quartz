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

use crate::settings::group;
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

group!(
    /// The settings of the section and its panel.
    Home {
        player: bool = true,
        /** From the calendars chosen for the clock. */
        events: bool = true,
        timer: bool = true,
        focus: bool = true,
        todo: bool = true,
        /** When a timer or a round ends, and when an event begins. */
        sound: bool = true,
        /** Which programs use the microphone or a camera. */
        capture: bool = true,
        /** Names of those that aren't said on the bar, with `;` between. */
        capture_quiet: String = String::new(),
        /** All in minutes. */
        work: f32 = 25.0,
        rest: f32 = 5.0,
        long_rest: f32 = 15.0,
        /** How many rounds until the long break. */
        rounds: f32 = 4.0,
        /// Goes on with the next round after a break, without anyone starting it.
        keep_going: bool = false,
    }
);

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
const MOST_TIMERS: usize = 20;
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

    /// The panel closed: what was seen to have ended goes. True if there was any.
    pub fn tidy(&mut self) -> bool {
        let seen = std::mem::take(&mut self.seen);
        let before = self.timers.len();
        self.timers.retain(|timer| !seen.contains(&timer.id));
        self.timers.len() != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::HOUR;

    const DAY: i64 = 24 * HOUR;
    /// Noon of the 100th day.
    const NOON: i64 = 100 * DAY + 12 * HOUR;

    fn at(at: i64) -> Now {
        let day = at.div_euclid(DAY);
        Now {
            at,
            day,
            midnight: day * DAY,
        }
    }

    fn said(ends: Vec<End>) -> String {
        ends.into_iter()
            .map(|end| end.words)
            .collect::<Vec<_>>()
            .join("; ")
    }

    #[test]
    fn timers_run_pause_and_end() {
        let (mut state, like) = (State::default(), Home::default());
        assert_eq!((state.length(), state.next_end()), (5 * MINUTE, None));
        let tea = state.start(3 * MINUTE, " Tea ", NOON).unwrap();
        let other = state.start(10 * MINUTE, "", NOON).unwrap();
        assert!(tea != other && state.length() == 10 * MINUTE);
        assert_eq!(state.next_end(), Some(NOON + 3 * MINUTE));
        // The seconds change when they're over, not when it's looked.
        assert_eq!(state.next_second(NOON, None), Some(NOON + SECOND));
        assert_eq!(state.next_second(NOON + 1, None), Some(NOON + SECOND));
        assert_eq!(
            state.next_second(NOON + SECOND, None),
            Some(NOON + 2 * SECOND)
        );

        let now = NOON + MINUTE;
        state.pause(tea, now);
        assert_eq!(state.timer(tea).unwrap().run, Run::Left(2 * MINUTE));
        assert_eq!(state.next_second(now, Some(Key::Timer(tea))), None);
        state.a_minute_more(tea, now);
        state.pause(tea, now + HOUR);
        let timer = state.timer(tea).unwrap();
        assert_eq!(
            (timer.run, timer.length),
            (Run::Ends(now + HOUR + 3 * MINUTE), 4 * MINUTE)
        );
        assert_eq!(said(state.look(at(NOON + 10 * MINUTE - 1), &like)), "");
        assert_eq!(
            said(state.look(at(NOON + 10 * MINUTE), &like)),
            "The timer of 10 min is over"
        );
        assert_eq!(said(state.look(at(NOON + 10 * MINUTE), &like)), "");
        assert!(state.is_lit() && state.see() && !state.is_lit() && !state.see());
        // Seen, it goes with the panel, unless it was started again.
        state.pause(other, NOON + HOUR);
        assert!(!state.tidy() && state.timers.len() == 2);
        state.end(tea);
        assert_eq!(
            said(state.look(at(NOON + 2 * HOUR), &like)),
            "The timer of 10 min is over"
        );
        state.see();
        assert!(state.tidy() && state.timers.is_empty());
    }

    #[test]
    fn a_minute_more_wakes_one_that_ended() {
        let mut state = State::default();
        let id = state.start(5 * MINUTE, "Tea", NOON).unwrap();
        state.look(at(NOON + HOUR), &Home::default());
        state.see();
        state.a_minute_more(id, NOON + HOUR);
        let timer = state.timer(id).unwrap();
        assert_eq!(
            (timer.run, timer.length),
            (Run::Ends(NOON + HOUR + MINUTE), MINUTE)
        );
        assert!(!state.tidy());
        for _ in 0..3000 {
            state.a_minute_more(id, NOON + HOUR);
        }
        let timer = state.timer(id).unwrap();
        assert_eq!(
            (timer.run, timer.length),
            (Run::Ends(NOON + HOUR + LONGEST), LONGEST)
        );
    }

    #[test]
    fn there_is_an_end_to_how_many() {
        let mut state = State::default();
        let started = (0..100).filter(|_| state.start(1, &"n".repeat(1000), NOON).is_some());
        assert_eq!(started.count(), MOST_TIMERS);
        assert_eq!(
            (state.timers[0].length, state.timers[0].name.len()),
            (SECOND, NAME)
        );
        let mut ids: Vec<_> = state.timers.iter().map(|timer| timer.id).collect();
        ids.dedup();
        assert_eq!(ids.len(), MOST_TIMERS);
    }

    #[test]
    fn a_clock_that_is_set_changes_nothing() {
        let mut state = State::default();
        let paused = state.start(5 * MINUTE, "", NOON).unwrap();
        state.pause(paused, NOON);
        state.start(5 * MINUTE, "", NOON);
        state.focus(at(NOON), &Home::default());
        let before = |state: &State, now| (state.next_end().unwrap() - now, state.worked(at(now)));
        let was = before(&state, NOON + MINUTE);
        state.shift(-3 * HOUR);
        assert_eq!(before(&state, NOON + MINUTE - 3 * HOUR), was);
        assert_eq!(state.timers[0].run, Run::Left(5 * MINUTE));
    }

    #[test]
    fn focus_goes_through_its_rounds() {
        let like = Home {
            rounds: 2.0,
            ..Home::default()
        };
        let (mut state, mut now) = (State::default(), NOON);
        state.focus(at(now), &like);
        let phase = |state: &State| {
            state
                .focus
                .map(|f| (f.phase, f.round, matches!(f.run, Run::Ends(_))))
        };
        assert_eq!(phase(&state), Some((Phase::Work, 1, true)));
        now += 25 * MINUTE;
        assert_eq!(
            said(state.look(at(now + 40), &like)),
            "Round 1 is over. Time for a break"
        );
        assert_eq!(phase(&state), Some((Phase::Break, 1, true)));
        assert!(state.is_lit() && state.see());
        // It started when the round ended, and not when that was noticed.
        assert_eq!(state.next_end(), Some(now + 5 * MINUTE));
        now += 5 * MINUTE;
        assert_eq!(said(state.look(at(now), &like)), "The break is over");
        assert_eq!(phase(&state), Some((Phase::Break, 1, false)));
        assert_eq!((state.next_end(), state.is_lit()), (None, true));
        state.focus(at(now), &like);
        assert_eq!(
            (phase(&state), state.is_lit()),
            (Some((Phase::Work, 2, true)), false)
        );
        assert_eq!(state.worked(at(now + MINUTE)), 26 * MINUTE);
        // A pause isn't work.
        state.pause_focus(at(now + 10 * MINUTE));
        now += HOUR;
        assert_eq!(state.worked(at(now)), 35 * MINUTE);
        state.focus(at(now), &like);
        now += 15 * MINUTE;
        assert_eq!(
            said(state.look(at(now), &like)),
            "Round 2 is over. Time for a long break"
        );
        assert_eq!(
            (state.worked(at(now)), state.rounds(at(now))),
            (50 * MINUTE, 2)
        );
        state.skip(at(now + MINUTE), &like);
        assert_eq!(phase(&state), Some((Phase::Work, 1, true)));
        state.skip(at(now + 4 * MINUTE), &like);
        assert_eq!(phase(&state), Some((Phase::Break, 1, true)));
        state.stop_focus(at(now + 5 * MINUTE));
        assert_eq!(
            (state.focus, state.worked(at(now + HOUR))),
            (None, 53 * MINUTE)
        );
        assert_eq!(state.worked(at(now + DAY)), 0);
    }

    #[test]
    fn it_goes_on_by_itself_only_if_someone_is_there() {
        let like = Home {
            keep_going: true,
            ..Home::default()
        };
        let mut state = State::default();
        state.focus(at(NOON), &like);
        state.look(at(NOON + 25 * MINUTE), &like);
        assert_eq!(
            said(state.look(at(NOON + 30 * MINUTE), &like)),
            "The break is over. The next round has started"
        );
        // The PC slept through the rest of the day.
        let later = NOON + 8 * HOUR;
        assert_eq!(
            said(state.look(at(later), &like)),
            "Round 2 is over. Time for a break; The break is over"
        );
        assert_eq!(
            (state.next_end(), state.worked(at(later))),
            (None, 50 * MINUTE)
        );
        // It waits from when the break ended.
        assert_eq!(state.focus.unwrap().run, Run::Ended(NOON + 60 * MINUTE));
    }

    #[test]
    fn only_todays_work_counts() {
        let like = Home {
            work: 60.0,
            ..Home::default()
        };
        let (mut state, midnight) = (State::default(), 101 * DAY);
        state.focus(at(midnight - 40 * MINUTE), &like);
        assert_eq!(state.worked(at(midnight - MINUTE)), 39 * MINUTE);
        assert_eq!(state.worked(at(midnight + 5 * MINUTE)), 5 * MINUTE);
        state.look(at(midnight + 30 * MINUTE), &like);
        assert_eq!(
            state.total,
            Total {
                day: 101,
                worked: 20 * MINUTE,
                rounds: 1
            }
        );
        // One that ended yesterday, while nobody looked.
        state.focus(at(102 * DAY - 2 * HOUR), &like);
        state.focus = None;
        state.focus(at(102 * DAY - 2 * HOUR), &like);
        state.look(at(102 * DAY + HOUR), &like);
        assert_eq!(
            (
                state.worked(at(102 * DAY + HOUR)),
                state.rounds(at(102 * DAY + HOUR))
            ),
            (0, 0)
        );
    }
}
