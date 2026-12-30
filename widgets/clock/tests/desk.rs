//! What's typed and dragged.

use crate::widgets::clock::code::home::{*, desk::*, time::MINUTE};
use quartz_widget::{Day, field::{self, Edit}};

struct Panel {
    state: State,
    desk: Desk,
    now: Now,
}

impl Panel {
    fn new() -> Self {
        let now = Now {
            at: 1_000_000,
            ..Now::default()
        };
        Self {
            state: State::default(),
            desk: Desk::default(),
            now,
        }
    }
    fn act(&mut self, does: Do) -> bool {
        self.now.at += 1;
        self.desk
            .act(does, &mut self.state, self.now, &Home::default())
            .changed
    }
    fn key(&mut self, key: field::Key) -> Done {
        self.now.at += 1;
        self.desk.key(key, &mut self.state, self.now)
    }
    fn time(&self) -> String {
        self.desk.text(Which::Time, &self.state)
    }
}

#[test]
fn a_timer_is_typed_picked_or_turned_to() {
    let mut panel = Panel::new();
    assert_eq!(panel.time(), "5:00");
    panel.act(Do::Type(Which::Time));
    // All of it is selected, so typing starts over.
    panel.desk.insert("90s");
    assert!(panel.key(field::Key::Enter).changed);
    assert_eq!(
        (panel.state.timers[0].length, panel.desk.is_typing()),
        (90_000, false)
    );
    assert_eq!(panel.time(), "1:30");
    panel.desk.step(true, &panel.state);
    assert_eq!(panel.time(), "2:00");
    panel.act(Do::Type(Which::Name));
    panel.desk.insert("Egg");
    assert!(panel.act(Do::Start));
    assert_eq!(
        (panel.state.timers[1].title(), panel.state.timers[1].length),
        ("Egg", 2 * MINUTE)
    );
    assert_eq!(panel.desk.text(Which::Name, &panel.state), "");
    // What can't be a time stays to be put right, and starts nothing.
    panel.act(Do::Type(Which::Time));
    panel.desk.insert("soon");
    assert!(!panel.key(field::Key::Enter).changed);
    assert!(panel.desk.wrong && panel.desk.caret(Which::Time) == Some((4, 0)));
    panel.desk.insert("3 Tea");
    assert!(!panel.desk.wrong && panel.key(field::Key::Enter).changed);
    assert_eq!(
        (panel.state.timers[2].title(), panel.state.timers[2].length),
        ("Tea", 3 * MINUTE)
    );
    assert!(panel.act(Do::Preset(15)) && panel.state.timers.len() == 4);
    // Wheel while it's typed.
    panel.act(Do::Type(Which::Time));
    panel.desk.step(false, &panel.state);
    assert_eq!(
        (panel.time().as_str(), panel.desk.caret(Which::Time)),
        ("10:00", Some((5, 0)))
    );
}

#[test]
fn the_list_is_written_in_place() {
    let mut panel = Panel::new();
    panel.act(Do::Type(Which::Add));
    for text in ["two", "one", "  "] {
        panel.desk.insert(text);
        assert_eq!(panel.key(field::Key::Enter).changed, text != "  ");
    }
    assert_eq!(panel.desk.caret(Which::Add), Some((2, 2)));
    let id = panel.state.todos[0].id;
    panel.act(Do::Type(Which::Todo(id)));
    panel.desk.insert("!");
    // A click elsewhere keeps it, and Escape doesn't.
    assert!(panel.act(Do::Unfold) && panel.state.todos[0].text == "one!");
    panel.act(Do::Type(Which::Todo(id)));
    panel.key(field::Key::Edit(Edit::BackWord, false));
    assert!(!panel.key(field::Key::Escape).changed && panel.state.todos[0].text == "one!");
    // Without any text it goes, and can come back.
    panel.act(Do::Type(Which::Todo(id)));
    panel.key(field::Key::All);
    assert!(panel.key(field::Key::Copy).copies && panel.key(field::Key::Paste).pastes);
    panel.key(field::Key::Edit(Edit::Back, false));
    assert!(panel.key(field::Key::Enter).changed && panel.state.todos.len() == 1);
    assert!(panel.act(Do::Undo) && panel.state.todos[0].text == "one!");
    assert!(!panel.act(Do::Undo));
    assert!(panel.act(Do::Delete(id)) && !panel.act(Do::Delete(id)));
    assert!(panel.act(Do::Undo));
    panel.act(Do::Tick(id));
    assert!(panel.act(Do::DeleteDone) && !panel.act(Do::DeleteDone));
    // Doing something else is the end of taking it back.
    panel.act(Do::Unfold);
    assert!(!panel.act(Do::Undo) && panel.state.todos.len() == 1);
}

#[test]
fn what_was_typed_waits_while_something_else_is_done() {
    let mut panel = Panel::new();
    panel.act(Do::Type(Which::Add));
    panel.desk.insert("half a");
    panel.act(Do::Type(Which::Name));
    assert_eq!(panel.desk.text(Which::Add, &panel.state), "half a");
    assert!(!panel.desk.leave(&mut panel.state));
    assert_eq!(panel.desk.text(Which::Add, &panel.state), "half a");
}

#[test]
fn a_weekly_event_is_on_the_days_chosen_for_it() {
    let mut panel = Panel::new();
    // A Monday.
    let monday = 20_815;
    assert_eq!(Day::from_number(monday).weekday(), 0);
    panel.act(Do::NewEvent(monday));
    panel.desk.insert("Run");
    panel.act(Do::SetRepeat(Repeat::Weekly));
    // Its own day is chosen, and the last one stays.
    panel.act(Do::SetWeekday(0));
    assert_eq!(panel.desk.draft.as_ref().unwrap().days, 1);
    panel.act(Do::SetWeekday(2));
    panel.act(Do::SaveEvent);
    let kept = panel.state.events[0].clone();
    let on: Vec<_> = (monday - 7..monday + 10).filter(|day| kept.is_on(*day)).map(|day| day - monday).collect();
    assert_eq!(on, [0, 2, 7, 9]);
    // One saved before there were days keeps its own.
    let old = Own { days: 0, ..kept.clone() };
    assert!(old.is_on(monday + 7) && !old.is_on(monday + 2));
    panel.act(Do::OpenEvent(kept.id));
    assert_eq!(panel.desk.draft.as_ref().unwrap().days, 0b101);
    // Any other repeat keeps none.
    panel.act(Do::SetRepeat(Repeat::Monthly));
    panel.act(Do::SaveEvent);
    assert_eq!(panel.state.events[0].days, 0);
}

#[test]
fn an_event_is_made_changed_and_taken_back() {
    let mut panel = Panel::new();
    panel.act(Do::NewEvent(20_900));
    panel.desk.insert("Rent");
    panel.act(Do::SetRepeat(Repeat::Monthly));
    panel.act(Do::SetColor(2));
    panel.act(Do::Type(Which::EventTime));
    panel.desk.insert("soon");
    // A time that isn't one is put right before it's kept.
    assert!(!panel.act(Do::SaveEvent) && panel.desk.draft.as_ref().unwrap().wrong);
    panel.key(field::Key::All);
    panel.desk.insert("9:30");
    assert!(panel.key(field::Key::Enter).changed && panel.desk.draft.is_none());
    let kept = panel.state.events[0].clone();
    assert_eq!(
        (kept.title.as_str(), kept.at, kept.repeat, kept.color),
        ("Rent", Some(570), Repeat::Monthly, 2)
    );
    // Opened again, it's the same one, and every time of it changes.
    panel.act(Do::OpenEvent(kept.id));
    assert_eq!(panel.desk.text(Which::EventTime, &panel.state), "09:30");
    panel.act(Do::MoveEvent(20_901));
    assert!(panel.act(Do::SaveEvent));
    assert_eq!(
        (panel.state.events.len(), panel.state.events[0].day),
        (1, 20_901)
    );
    panel.act(Do::OpenEvent(kept.id));
    panel.act(Do::Type(Which::EventTitle));
    panel.desk.insert(" day");
    assert!(!panel.key(field::Key::Escape).changed && panel.desk.draft.is_none());
    assert_eq!(panel.state.events[0].title, "Rent");
    panel.act(Do::OpenEvent(kept.id));
    assert!(panel.act(Do::DeleteEvent) && panel.state.events.is_empty());
    assert!(panel.act(Do::UndoEvent) && panel.state.events.len() == 1);
    // Nothing typed is all day, without a title it still has one.
    panel.act(Do::NewEvent(5));
    assert!(panel.act(Do::SaveEvent));
    assert_eq!(
        (
            panel.state.events[1].title.as_str(),
            panel.state.events[1].at
        ),
        ("Event", None)
    );
    assert_ne!(panel.state.events[0].id, panel.state.events[1].id);
}

#[test]
fn the_middle_button_does_what_fits() {
    let (mut state, like, now) = (
        State::default(),
        Home::default(),
        Now {
            at: 5,
            ..Now::default()
        },
    );
    let id = state.start(MINUTE, "", 5).unwrap();
    toggle(&mut state, Key::Timer(id), now, &like);
    assert_eq!(state.timers[0].run, Run::Left(MINUTE));
    toggle(&mut state, Key::Timer(id), now, &like);
    let later = Now {
        at: 5 + MINUTE,
        ..now
    };
    state.look(later, &like);
    toggle(&mut state, Key::Timer(id), later, &like);
    assert!(state.timers.is_empty());
    state.focus(now, &like);
    state.look(
        Now {
            at: 60 * MINUTE,
            ..now
        },
        &like,
    );
    toggle(&mut state, Key::Focus, later, &like);
    assert!(!state.is_lit() && state.next_end().is_none());
    toggle(&mut state, Key::Focus, later, &like);
    assert_eq!(state.focus.unwrap().round, 2);
    assert!(state.next_end().is_some());
}
