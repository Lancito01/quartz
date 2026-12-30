//! The file.

use crate::widgets::clock::code::home::{*, store::{self, *}, time::MINUTE};
use quartz_widget::json::{Map, json};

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
        repeat: Repeat::Monthly,
        days: 0,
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
    let mut state = store::read(&long.to_string()).state;
    state.settle(NOON);
    assert_eq!(state.todos[0].text.chars().count(), todo::LONGEST);
    assert_eq!(state.timers[0].run, Run::Ends(NOON + time::LONGEST));
    // What's in the far future or past doesn't break anything.
    let wild = json!({"focus": {"phase": "work", "round": 4_000_000_000u32, "length": 5, "ends": i64::MIN + 5, "since": 0}});
    let mut state = store::read(&wild.to_string()).state;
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
