//! What's kept in `home.json`. It has what its owner wrote, so nothing of it goes anywhere else.

use super::{Focus, NAME, Own, Phase, Run, State, Timer, Todo, Total, own, time, todo};
use serde::{Deserialize, Serialize};
use quartz_widget::json::{self, Map, Value, json};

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
        match json::from_value(one) {
            Ok(one) => good.push(one),
            Err(_) => *whole = false,
        }
    }
    good
}

fn one<T: for<'a> Deserialize<'a>>(value: Option<Value>, whole: &mut bool) -> Option<T> {
    let read = json::from_value(value.filter(|value| !value.is_null())?);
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
    let Ok(Value::Object(mut all)) = json::from_str(text) else {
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
    let mut all = json::to_value(all).unwrap_or_else(|_| json!({}));
    if let Value::Object(all) = &mut all {
        all.extend(more.clone());
    }
    json::to_string_pretty(&all).unwrap_or_default() + "\n"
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

