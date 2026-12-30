//! The list.

use crate::widgets::clock::code::home::{*, todo::{LONGEST, MOST}};

fn with(texts: &str) -> State {
    let mut state = State::default();
    texts
        .chars()
        .rev()
        .for_each(|c| assert!(state.add(&c.to_string(), 5)));
    state
}

fn order(state: &State) -> String {
    state.todos.iter().map(|todo| todo.text.clone()).collect()
}

fn id(state: &State, text: &str) -> u64 {
    state
        .todos
        .iter()
        .find(|todo| todo.text == text)
        .unwrap()
        .id
}

#[test]
fn they_are_added_ticked_written_and_deleted() {
    let mut state = with("abcd");
    assert!(!state.add("  ", 5) && order(&state) == "abcd");
    let (b, c) = (id(&state, "b"), id(&state, "c"));
    state.tick(b);
    assert_eq!(state.open().count(), 3);
    assert!(
        state
            .write(c, "  \u{1f469}\u{200d}\u{1f4bb} שלום ")
            .is_empty()
    );
    assert_eq!(
        state.todo(c).unwrap().text,
        "\u{1f469}\u{200d}\u{1f4bb} שלום"
    );
    // Nothing left of the text is as good as deleted.
    let gone = state.write(c, " ");
    assert_eq!((gone.len(), gone[0].0), (1, 2));
    state.put_back(gone.clone());
    state.put_back(gone);
    assert_eq!(state.todos.len(), 4);
    assert_eq!(state.todos[2].id, c);
    state.tick(c);
    let gone = state.delete_done();
    assert_eq!(order(&state), "ad");
    state.put_back(gone);
    assert_eq!([state.todos[1].id, state.todos[2].id], [b, c]);
    state.add(&"é".repeat(10_000), 5);
    assert_eq!(state.todos[0].text.chars().count(), LONGEST);
    let mut full = State::default();
    assert_eq!((0..3000).filter(|_| full.add("x", 5)).count(), MOST);
}

#[test]
fn the_order_is_that_of_those_like_it() {
    let mut state = with("aBcDe");
    for text in ["B", "D"] {
        state.tick(id(&state, text));
    }
    let (a, c, e) = (id(&state, "a"), id(&state, "c"), id(&state, "e"));
    assert!(
        !state.nudge(a, false)
            && !state.nudge(e, true)
            && !state.arrange(c, 1)
            && !state.arrange(e, 9)
    );
    assert_eq!(order(&state), "aBcDe");
    assert!(state.nudge(a, true));
    assert_eq!(
        state.open().map(|todo| todo.id).collect::<Vec<_>>(),
        [c, a, e]
    );
    assert!(state.arrange(e, 0));
    assert_eq!(
        state.open().map(|todo| todo.id).collect::<Vec<_>>(),
        [e, c, a]
    );
    let d = id(&state, "D");
    assert!(state.nudge(d, false));
    assert_eq!(
        state
            .done()
            .map(|todo| todo.text.as_str())
            .collect::<String>(),
        "DB"
    );
    assert!(!state.nudge(12345, true) && !state.arrange(12345, 0));
}
