//! Timers and focus.

use crate::widgets::clock::code::home::{*, time::{HOUR, LONGEST, MINUTE, SECOND}};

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
