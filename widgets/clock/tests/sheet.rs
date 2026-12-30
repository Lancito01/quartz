//! The panel beside the calendar.

use crate::widgets::clock::code::home::{*, sheet::*, time::MINUTE};
use quartz_widget::{flyout::*, lay::{self, APART, Column, part}};

const NOW: Now = Now {
    at: 50_000_000,
    day: 0,
    midnight: 0,
};

fn full() -> (State, Desk) {
    let (mut state, desk) = (State::default(), Desk::default());
    state.start(5 * MINUTE, "Tea", NOW.at);
    let id = state.start(MINUTE, "", NOW.at).unwrap();
    state.pause(id, NOW.at);
    state.start(1000, "Egg", NOW.at - 3 * MINUTE);
    state.focus(NOW, &Home::default());
    state.look(NOW, &Home::default());
    for text in ["d", "c", "b", "a"] {
        state.add(text, 7);
    }
    let done = state.todos[2].id;
    state.tick(done);
    (state, desk)
}

fn sheet(state: &State, desk: &Desk, like: &Home) -> Sheet {
    any_sheet(state, desk, like).unwrap()
}

fn any_sheet(state: &State, desk: &Desk, like: &Home) -> Option<Sheet> {
    let shown = Shown {
        state,
        desk,
        like,
        now: NOW,
        rem: 14.0,
        cards: &[],
        capture: &[],
    };
    // As on a narrow monitor.
    match (shown.sheet(), shown.list_sheet()) {
        (Some(one), Some(two)) => Some(lay::together(one, two, 14.0, 0.0)),
        (one, two) => one.or(two),
    }
}

#[test]
fn everything_has_its_place_name_and_id() {
    let (state, mut desk) = full();
    desk.unfolded = true;
    let mut other = state.clone();
    desk.deleted = other.delete(state.todos[0].id);
    for (state, desk) in [
        (&other, &desk),
        (&state, &Desk::default()),
        (&State::default(), &Desk::default()),
    ] {
        let sheet = sheet(state, desk, &Home::default());
        let mut ids: Vec<_> = sheet.parts.iter().map(|part| &part.id).collect();
        ids.sort();
        let count = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), count);
        for part in &sheet.parts {
            assert!(part.act.is_none() || !part.name.is_empty(), "{}", part.id);
            assert!(
                part.rect.x >= 0.0
                    && part.rect.end() <= sheet.width
                    && part.rect.bottom() <= sheet.height,
                "{part:?}"
            );
        }
        // Nothing that can be clicked is on something else that can.
        let acts: Vec<_> = sheet
            .parts
            .iter()
            .filter(|part| part.act.is_some())
            .collect();
        for (at, one) in acts.iter().enumerate() {
            for other in &acts[..at] {
                let (a, b) = (one.rect, other.rect);
                let apart =
                    a.x >= b.end() || b.x >= a.end() || a.y >= b.bottom() || b.y >= a.bottom();
                assert!(apart, "{} {}", one.id, other.id);
            }
        }
    }
}

#[test]
fn what_is_turned_off_is_not_there() {
    let (state, desk) = full();
    let like = |timer, focus, todo| Home {
        timer,
        focus,
        todo,
        ..Home::default()
    };
    let has = |sheet: &Sheet| {
        ["timer tile", "focus tile", "list tile"].map(|id| sheet.find(id).is_some())
    };
    assert_eq!(
        has(&sheet(&state, &desk, &like(true, false, true))),
        [true, false, true]
    );
    assert_eq!(
        has(&sheet(&state, &desk, &like(false, true, false))),
        [false, true, false]
    );
    assert!(any_sheet(&state, &desk, &like(false, false, false)).is_none());
    let card = |id: &str| {
        let mut column = Column::new(14.0);
        let tile = column.tile(40.0, APART);
        column.put(part(id, tile, Look::Tile { lit: false }));
        column.end()
    };
    let cards = [card("one"), card("two")];
    let like = like(false, false, false);
    let shown = Shown {
        state: &state,
        desk: &desk,
        like: &like,
        now: NOW,
        rem: 14.0,
        cards: &cards,
        capture: &[],
    };
    let sheet = shown.sheet().unwrap();
    let [one, two] = ["one", "two"].map(|id| sheet.find(id).unwrap().rect);
    assert!(one.bottom() < two.y && two.bottom() < sheet.height);
    // By itself it's as it would be without this around it.
    let alone = Shown { cards: &cards[..1], ..shown };
    assert_eq!(alone.sheet().unwrap(), cards[0]);
}

#[test]
fn it_says_what_runs() {
    let (state, desk) = full();
    let sheet = sheet(&state, &desk, &Home::default());
    let said = |id: &str| sheet.find(id).unwrap().name.as_str();
    let ids: Vec<_> = state.timers.iter().map(|timer| timer.id).collect();
    assert_eq!(said(&format!("timer {} left", ids[0])), "Tea, 5:00");
    assert_eq!(said(&format!("timer {} pause", ids[1])), "Go on: Timer");
    assert_eq!(
        said(&format!("timer {} left", ids[2])),
        "Egg ended 2 min ago, 0:00"
    );
    assert_eq!(said("focus left"), "Round 1 of 4, 25:00");
    assert_eq!(said("focus today"), "Nothing yet today");
    assert_eq!(said("list fold"), "Done 1");
}

#[test]
fn the_one_that_is_dragged_makes_room() {
    let (state, mut desk) = full();
    let ids: Vec<_> = state.open().map(|todo| todo.id).collect();
    let like = Home::default();
    let order = |desk: &Desk| {
        let sheet = sheet(&state, desk, &like);
        let mut rows: Vec<_> = ids
            .iter()
            .map(|id| (sheet.find(&row_of(*id)).unwrap().rect.y, *id))
            .collect();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        rows.into_iter().map(|row| row.1).collect::<Vec<_>>()
    };
    desk.held = Some((ids[0], 1));
    assert_eq!(order(&desk), [ids[1], ids[0], ids[2]]);
    // Wherever it's held, it goes to the row under it.
    for held in 0..3 {
        desk.held = Some((ids[0], held));
        let now = sheet(&state, &desk, &like);
        let shown = Shown {
            state: &state,
            desk: &desk,
            like: &like,
            now: NOW,
            rem: 14.0,
            cards: &[],
            capture: &[],
        };
        let order = order(&desk);
        for (at, id) in order.iter().enumerate() {
            let rect = now.find(&row_of(*id)).unwrap().rect;
            assert_eq!(shown.place_at(&now, ids[0], rect.y + rect.height / 2.0), at);
        }
        assert_eq!(
            [
                shown.place_at(&now, ids[0], -99.0),
                shown.place_at(&now, ids[0], 9999.0)
            ],
            [0, 2]
        );
    }
    assert_eq!(
        (
            todo_of("todo 12 tick"),
            todo_of("todo 12"),
            todo_of("todo x")
        ),
        (Some(12), Some(12), None)
    );
}

#[test]
fn long_texts_are_read_in_lines() {
    let text = wrap(&format!("{} {}", "word ".repeat(30), "x".repeat(130)));
    assert!(text.lines().count() > 4 && text.lines().all(|line| line.chars().count() <= 56));
    assert_eq!(wrap("short"), "short");
}
