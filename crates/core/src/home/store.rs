//! What's kept in `home.json`. It has what its owner wrote, so nothing of it goes anywhere else.

use super::{Focus, NAME, Own, Phase, Run, State, Timer, Todo, Total, own, time, todo};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// Larger isn't ours: a full list is under 5 MB even if each letter takes four bytes.
pub const LARGEST: usize = 8 << 20;

/// What a file says, and whether all of it could be read. One that isn't `whole` has to be kept before it's replaced.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Read {
    pub state: State,
    pub whole: bool,
    /// What's in it that this version doesn't know.
    pub more: Map<String, Value>,
}

fn list<T: for<'a> Deserialize<'a>>(value: Option<Value>, whole: &mut bool) -> Vec<T> {
    let all = match value {
        None => return Vec::new(),
        Some(Value::Array(all)) => all,
        Some(_) => {
            *whole = false;
            return Vec::new();
        }
    };
    let mut good = Vec::new();
    for one in all {
        match serde_json::from_value(one) {
            Ok(one) => good.push(one),
            Err(_) => *whole = false,
        }
    }
    good
}

fn one<T: for<'a> Deserialize<'a>>(value: Option<Value>, whole: &mut bool) -> Option<T> {
    let read = serde_json::from_value(value.filter(|value| !value.is_null())?);
    *whole &= read.is_ok();
    read.ok()
}

/// No file is an empty text.
pub fn read(text: &str) -> Read {
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Read {
            whole: true,
            ..Read::default()
        };
    }
    let Ok(Value::Object(mut all)) = serde_json::from_str(text) else {
        return Read::default();
    };
    let mut whole = true;
    let mut take = |name: &str| all.remove(name);
    let mut state = State {
        timers: list::<Timer>(take("timers"), &mut whole),
        focus: one::<Focus>(take("focus"), &mut whole),
        over: one::<(Phase, i64)>(take("over"), &mut whole),
        total: one::<Total>(take("total"), &mut whole).unwrap_or_default(),
        todos: list::<Todo>(take("todos"), &mut whole),
        events: list::<Own>(take("events"), &mut whole),
        last: one::<i64>(take("last"), &mut whole).unwrap_or_default(),
        seen: Vec::new(),
    };
    let mut ids = std::collections::HashSet::new();
    state.timers.retain(|timer| ids.insert(timer.id));
    state.todos.retain(|todo| ids.insert(todo.id));
    state.events.retain(|event| ids.insert(event.id));
    for event in &mut state.events {
        cut(&mut event.title, own::TITLE);
        event.at = event.at.filter(|at| *at < 24 * 60);
        event.color = event.color.min(own::COLORS.len() as u8 - 1);
        // Some ten thousand years around now.
        event.day = event.day.clamp(-4_000_000, 4_000_000);
    }
    for timer in &mut state.timers {
        timer.length = timer.length.clamp(time::SHORTEST, time::LONGEST);
        cut(&mut timer.name, NAME);
    }
    for todo in &mut state.todos {
        cut(&mut todo.text, todo::LONGEST);
    }
    if let Some(focus) = &mut state.focus {
        focus.length = focus.length.clamp(time::SHORTEST, time::LONGEST);
    }
    state.last = state.last.clamp(0, time::LONGEST);
    Read {
        state,
        whole,
        more: all,
    }
}

fn cut(text: &mut String, most: usize) {
    if let Some((at, _)) = text.char_indices().nth(most) {
        text.truncate(at);
    }
}

/// Never sees nothing left to do as nothing written: an empty state is a file too.
pub fn write(state: &State, more: &Map<String, Value>) -> String {
    #[derive(Serialize)]
    struct All<'a> {
        timers: &'a [Timer],
        focus: Option<Focus>,
        over: Option<(Phase, i64)>,
        total: Total,
        last: i64,
        todos: &'a [Todo],
        events: &'a [Own],
    }
    let all = All {
        timers: &state.timers,
        focus: state.focus,
        over: state.over,
        total: state.total,
        last: state.last,
        todos: &state.todos,
        events: &state.events,
    };
    let mut all = serde_json::to_value(all).unwrap_or_else(|_| json!({}));
    if let Value::Object(all) = &mut all {
        all.extend(more.clone());
    }
    serde_json::to_string_pretty(&all).unwrap_or_default() + "\n"
}

impl State {
    /// What was read at a start, where the clock may have been set back since: nothing has more left than it takes.
    pub fn settle(&mut self, now: i64) {
        let fit = |run: &mut Run, length| match run {
            Run::Ends(at) => *at = (*at).min(now + length),
            Run::Left(left) => *left = (*left).clamp(0, length),
            Run::Ended(at) => *at = (*at).min(now),
        };
        self.timers
            .iter_mut()
            .for_each(|timer| fit(&mut timer.run, timer.length));
        if let Some(focus) = &mut self.focus {
            fit(&mut focus.run, focus.length);
            focus.since = focus.since.min(now);
        }
    }
}

/// Both changes together: one made here, `ours`, and one someone else wrote meanwhile, `theirs`, each since `base`. Ours
/// wins where they changed the same.
pub fn merged(base: &State, ours: &State, theirs: &State) -> State {
    fn pick<T: PartialEq + Clone>(base: &T, ours: &T, theirs: &T) -> T {
        if ours == base { theirs } else { ours }.clone()
    }
    let total = if ours.total.day == theirs.total.day {
        let before = if base.total.day == ours.total.day {
            base.total
        } else {
            Total::default()
        };
        Total {
            day: ours.total.day,
            worked: theirs.total.worked + (ours.total.worked - before.worked).max(0),
            rounds: theirs.total.rounds + ours.total.rounds.saturating_sub(before.rounds),
        }
    } else {
        *[&ours.total, &theirs.total]
            .into_iter()
            .max_by_key(|total| total.day)
            .unwrap_or(&ours.total)
    };
    State {
        timers: lists(&base.timers, &ours.timers, &theirs.timers, |timer| timer.id),
        focus: pick(&base.focus, &ours.focus, &theirs.focus),
        over: pick(&base.over, &ours.over, &theirs.over),
        total,
        todos: lists(&base.todos, &ours.todos, &theirs.todos, |todo| todo.id),
        events: lists(&base.events, &ours.events, &theirs.events, |event| event.id),
        last: pick(&base.last, &ours.last, &theirs.last),
        seen: ours.seen.clone(),
    }
}

fn lists<T: PartialEq + Clone>(
    base: &[T],
    ours: &[T],
    theirs: &[T],
    id: impl Fn(&T) -> u64,
) -> Vec<T> {
    let find = |all: &[T], one: &T| all.iter().find(|other| id(other) == id(one)).cloned();
    // One that both have: ours if we changed it.
    let both = |one: &T| match (find(base, one), find(ours, one), find(theirs, one)) {
        (Some(before), Some(our), Some(their)) => Some(if our == before { their } else { our }),
        // Deleted by one of us, which only stands if the other left it alone.
        (Some(before), Some(our), None) => (our != before).then_some(our),
        (Some(before), None, Some(their)) => (their != before).then_some(their),
        (None, Some(our), _) => Some(our),
        (None, None, their) => their,
        (Some(_), None, None) => None,
    };
    let order = |all: &[T], of: &[T]| -> Vec<u64> {
        all.iter()
            .filter(|one| find(of, one).is_some())
            .map(&id)
            .collect()
    };
    let moved = order(base, ours) != order(ours, base);
    let (first, second) = if moved {
        (ours, theirs)
    } else {
        (theirs, ours)
    };
    let mut all: Vec<T> = first.iter().filter_map(&both).collect();
    for (at, one) in second.iter().enumerate() {
        let new = both(one).filter(|one| !all.iter().any(|other| id(other) == id(one)));
        if let Some(new) = new {
            // After what it follows there.
            let after = second[..at]
                .iter()
                .rev()
                .find_map(|before| all.iter().position(|other| id(other) == id(before)));
            all.insert(after.map_or(0, |at| at + 1), new);
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::home::{Home, Now, time::MINUTE};

    const NOON: i64 = 1_800_000_000_000;

    fn full() -> State {
        let mut state = State::default();
        let now = Now {
            at: NOON,
            day: 20_833,
            midnight: NOON - 1000,
        };
        state.start(5 * MINUTE, "Tea \"\u{1f375}\"", NOON);
        let paused = state.start(MINUTE, "", NOON).unwrap();
        state.pause(paused, NOON + 5);
        state.start(1000, "Over", NOON);
        state.focus(now, &Home::default());
        state.add("שלום\u{202e} abc", NOON);
        state.add("two", NOON);
        let two = state.todos[0].id;
        state.tick(two);
        state.look(
            Now {
                at: NOON + 2000,
                ..now
            },
            &Home::default(),
        );
        state.over = Some((Phase::Break, NOON));
        let event = Own {
            id: 0,
            title: "Rent".into(),
            day: 20_900,
            at: Some(600),
            repeat: super::super::Repeat::Monthly,
            color: 3,
        };
        state.keep_event(event, NOON);
        state.total = Total {
            day: 20_833,
            worked: 7,
            rounds: 2,
        };
        state
    }

    #[test]
    fn what_is_written_is_read_again() {
        let state = full();
        let mut more = Map::new();
        more.insert("later".into(), json!({"a": [1]}));
        let text = write(&state, &more);
        assert_eq!(
            read(&text),
            Read {
                state,
                whole: true,
                more
            }
        );
        assert_eq!(
            read(""),
            Read {
                whole: true,
                ..Read::default()
            }
        );
        let empty = read(&write(&State::default(), &Map::new()));
        assert!(empty.whole && empty.state == State::default());
        assert!(
            text.contains(&format!("\"ends\": {}", NOON + 5 * MINUTE)),
            "{text}"
        );
    }

    #[test]
    fn what_cannot_be_read_is_said_and_the_rest_stays() {
        let text = write(&full(), &Map::new());
        // Half of it, wherever it was cut.
        for end in (1..text.trim_end().len()).filter(|end| text.is_char_boundary(*end)) {
            assert!(!read(&text[..end]).whole, "{end}");
        }
        for wrong in [
            "[]",
            "7",
            "\"\"",
            "{\"todos\": 5}",
            "{\"timers\": [{\"id\": \"x\"}]}",
            "{\"focus\": true}",
        ] {
            assert!(!read(wrong).whole, "{wrong}");
        }
        let some = r#"{"todos": [{"id": 1, "text": "a"}, {"id": 2}, 7, {"id": 1, "text": "again"}], "last": -5}"#;
        let read = read(some);
        assert_eq!(
            (read.whole, read.state.todos.len(), read.state.last),
            (false, 1, 0)
        );
        let long = json!({"todos": [{"id": 1, "text": "é".repeat(100_000)}],
            "timers": [{"id": 2, "length": i64::MAX, "ends": i64::MAX}]});
        let mut state = super::read(&long.to_string()).state;
        state.settle(NOON);
        assert_eq!(state.todos[0].text.chars().count(), todo::LONGEST);
        assert_eq!(state.timers[0].run, Run::Ends(NOON + time::LONGEST));
        // What's in the far future or past doesn't break anything.
        let wild = json!({"focus": {"phase": "work", "round": 4_000_000_000u32, "length": 5, "ends": i64::MIN + 5, "since": 0}});
        let mut state = super::read(&wild.to_string()).state;
        state.settle(NOON);
        state.look(
            Now {
                at: NOON,
                ..Now::default()
            },
            &Home::default(),
        );
    }

    #[test]
    fn two_who_write_keep_what_both_did() {
        let mut base = State::default();
        for text in ["e", "d", "c", "b", "a"] {
            base.add(text, 5);
        }
        let id = |text: &str| base.todos.iter().find(|todo| todo.text == text).unwrap().id;
        let (mut ours, mut theirs) = (base.clone(), base.clone());
        ours.delete(id("a"));
        ours.write(id("b"), "B");
        ours.delete(id("e"));
        theirs.tick(id("b"));
        theirs.write(id("e"), "E");
        theirs.delete(id("c"));
        theirs.todos.insert(
            3,
            Todo {
                id: 999,
                text: "new".into(),
                done: false,
            },
        );
        ours.start(MINUTE, "x", 5000);
        theirs.start(MINUTE, "y", 6000);
        let texts = |state: &State| {
            state
                .todos
                .iter()
                .map(|todo| todo.text.clone())
                .collect::<Vec<_>>()
                .join(" ")
        };
        let both = merged(&base, &ours, &theirs);
        assert_eq!(texts(&both), "B d new E");
        assert_eq!(both.timers.len(), 2);
        // Our order stays, with theirs put in.
        ours.nudge(id("d"), false);
        ours.nudge(id("d"), false);
        assert_eq!(texts(&merged(&base, &ours, &theirs)), "d new E B");
        assert_eq!(merged(&base, &base, &theirs), theirs);
        assert_eq!(merged(&base, &ours, &base), ours);

        let total = |worked, rounds| Total {
            day: 3,
            worked,
            rounds,
        };
        (base.total, ours.total, theirs.total) = (total(10, 1), total(15, 2), total(30, 3));
        assert_eq!(merged(&base, &ours, &theirs).total, total(35, 4));
        ours.total = Total {
            day: 4,
            worked: 1,
            rounds: 0,
        };
        assert_eq!(merged(&base, &ours, &theirs).total, ours.total);
    }
}
