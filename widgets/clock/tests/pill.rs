//! What runs, on the bar.

use crate::widgets::clock::code::home::{*, pill::widest, time::MINUTE};

#[test]
fn the_first_to_end_shows_until_another_is_picked() {
    let mut state = State::default();
    assert_eq!((state.pill(0, None), state.turn(0, None, 1)), (None, None));
    let long = state.start(20 * MINUTE, "Bread", 1).unwrap();
    let short = state.start(10 * MINUTE, "", 1).unwrap();
    let paused = state.start(MINUTE, "Egg", 1).unwrap();
    state.pause(paused, 1);
    let keys: Vec<_> = state.pills(1).iter().map(|pill| pill.key).collect();
    assert_eq!(keys, [short, long, paused].map(Key::Timer));
    let pill = state.pill(1 + 5 * MINUTE, None).unwrap();
    assert_eq!(
        (
            pill.title.as_str(),
            pill.left.as_deref(),
            pill.widest.as_str()
        ),
        ("Timer", Some("5:00"), "00:00")
    );
    assert_eq!((pill.share, pill.paused, pill.lit), (0.5, false, false));
    let turned = state.turn(1, None, 1);
    assert_eq!(turned, Some(Key::Timer(long)));
    assert_eq!(state.turn(1, turned, 1), Some(Key::Timer(paused)));
    assert_eq!(state.turn(1, None, -1), Some(Key::Timer(paused)));
    assert!(state.pill(1, Some(Key::Timer(paused))).unwrap().paused);
    assert_eq!(
        state.pill(1, Some(Key::Timer(99))).unwrap().key,
        Key::Timer(short)
    );
    // What ended comes before what was picked.
    let now = Now {
        at: 1 + 10 * MINUTE,
        ..Now::default()
    };
    state.look(now, &Home::default());
    let pill = state.pill(now.at, turned).unwrap();
    assert_eq!(
        (pill.title.as_str(), pill.left, pill.lit),
        ("Timer is over", None, true)
    );
    state.see();
    assert_eq!(state.pill(now.at, None).unwrap().key, Key::Timer(long));
}

#[test]
fn focus_says_what_it_is() {
    let (mut state, like) = (State::default(), Home::default());
    let at = |at| Now {
        at,
        ..Now::default()
    };
    state.focus(at(0), &like);
    let title = |state: &State, now| {
        let pill = state.pill(now, None).unwrap();
        (
            pill.title,
            pill.left.unwrap_or_default(),
            pill.lit,
            pill.paused,
        )
    };
    assert_eq!(
        title(&state, 0),
        ("Focus".into(), "25:00".into(), false, false)
    );
    state.look(at(26 * MINUTE), &like);
    assert_eq!(
        title(&state, 26 * MINUTE),
        ("Break".into(), "4:00".into(), true, false)
    );
    state.look(at(40 * MINUTE), &like);
    assert_eq!(
        title(&state, 40 * MINUTE),
        ("Break is over".into(), String::new(), true, false)
    );
    state.see();
    assert_eq!(
        title(&state, 40 * MINUTE),
        ("Focus".into(), String::new(), false, true)
    );
}

#[test]
fn digits_do_not_change_how_wide_it_is() {
    for length in [59_000, 5 * MINUTE, 10 * MINUTE, 60 * MINUTE, 600 * MINUTE] {
        let room = widest(length).len();
        assert!(
            (0..=length)
                .step_by(977)
                .all(|left| time::clock(left).len() <= room)
        );
    }
}
