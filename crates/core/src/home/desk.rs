//! The panel while it's open: what's typed in it, what's unfolded, and what each click and key does to the rest.

use super::{
    Home, Key, NAME, Now, Own, Repeat, State,
    own::{self, read_time},
    time, todo,
    todo::Deleted,
};
use crate::field::{self, Field};

/// Where something can be typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Time,
    Name,
    /// The next one of the list.
    Add,
    Todo(u64),
    /// Of the event that's being made or changed.
    EventTitle,
    EventTime,
}

/// What can be done on the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    Type(Which),
    /// Starts a timer of so many minutes, or of what's typed.
    Preset(u16),
    Start,
    Pause(u64),
    More(u64),
    End(u64),
    Focus,
    PauseFocus,
    Skip,
    StopFocus,
    Tick(u64),
    Delete(u64),
    DeleteDone,
    Undo,
    Unfold,
    /// Opens the editor for a new event on this day, or for one there is, whose day is given.
    NewEvent(i64),
    OpenEvent(u64),
    /// To this day, while the editor is open.
    MoveEvent(i64),
    SetRepeat(Repeat),
    SetColor(u8),
    SaveEvent,
    CancelEvent,
    DeleteEvent,
    UndoEvent,
}

/// An event while it's in the editor.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Draft {
    /// 0 for one that's new.
    pub id: u64,
    pub day: i64,
    pub title: String,
    pub time: String,
    pub repeat: Repeat,
    pub color: u8,
    /// What's typed for the time can't be one.
    pub wrong: bool,
}

/// What came of something, for whoever shows and keeps it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Done {
    /// The state is another, and has to be kept.
    pub changed: bool,
    /// What's selected goes to the clipboard, or what's there is wanted.
    pub copies: bool,
    pub pastes: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Desk {
    pub typing: Option<(Which, Field)>,
    /// What's in the fields while nobody types there.
    time: String,
    name: String,
    add: String,
    /// What's typed for the time can't be one.
    pub wrong: bool,
    pub unfolded: bool,
    pub deleted: Deleted,
    /// The one that's dragged, and which it would be among those like it.
    pub held: Option<(u64, usize)>,
    pub draft: Option<Draft>,
    /// The event that was deleted last, to take that back.
    pub gone: Option<Own>,
}

impl Desk {
    /// What's in a field.
    pub fn text(&self, which: Which, state: &State) -> String {
        match &self.typing {
            Some((of, field)) if *of == which => return field.text.clone(),
            _ => {}
        }
        match which {
            Which::Time if self.time.is_empty() => time::clock(state.length()),
            Which::Time => self.time.clone(),
            Which::Name => self.name.clone(),
            Which::Add => self.add.clone(),
            Which::Todo(id) => state
                .todo(id)
                .map(|todo| todo.text.clone())
                .unwrap_or_default(),
            Which::EventTitle | Which::EventTime => {
                let of = |draft: &Draft| match which {
                    Which::EventTitle => draft.title.clone(),
                    _ => draft.time.clone(),
                };
                self.draft.as_ref().map(of).unwrap_or_default()
            }
        }
    }

    /// Where the caret is, and the other end of what's selected.
    pub fn caret(&self, which: Which) -> Option<(usize, usize)> {
        let (of, field) = self.typing.as_ref()?;
        (*of == which).then_some((field.caret, field.anchor))
    }

    /// Starts to type there, with all of it selected if that's what's wanted most.
    pub fn begin(&mut self, which: Which, state: &mut State) -> bool {
        if self.typing.as_ref().is_some_and(|(of, _)| *of == which) {
            return false;
        }
        let changed = self.finish(state);
        let most = match which {
            Which::Time | Which::Name => NAME,
            Which::Add | Which::Todo(_) => todo::LONGEST,
            Which::EventTitle => own::TITLE,
            Which::EventTime => 12,
        };
        let mut field = Field::with(&self.text(which, state), most);
        if which == Which::Time {
            field.select_all();
        }
        self.typing = Some((which, field));
        changed
    }

    /// Done with typing: what was changed in the list stays. True if anything was.
    pub fn finish(&mut self, state: &mut State) -> bool {
        let Some((which, field)) = self.typing.take() else {
            return false;
        };
        let text = field.text;
        match which {
            Which::Time => {
                self.wrong = !text.trim().is_empty() && time::read(&text).is_none();
                self.time = text.trim().into();
            }
            Which::Name => self.name = text,
            Which::Add => self.add = text,
            Which::Todo(id) => {
                if state.todo(id).is_some_and(|todo| todo.text != text.trim()) {
                    let gone = state.write(id, &text);
                    if !gone.is_empty() {
                        self.deleted = gone;
                    }
                    return true;
                }
            }
            Which::EventTitle => {
                if let Some(draft) = &mut self.draft {
                    draft.title = text;
                }
            }
            Which::EventTime => {
                if let Some(draft) = &mut self.draft {
                    draft.wrong = read_time(&text).is_none();
                    draft.time = text.trim().into();
                }
            }
        }
        false
    }

    /// Whether someone types here.
    pub fn is_typing(&self) -> bool {
        self.typing.is_some()
    }

    fn start(&mut self, state: &mut State, now: Now) -> bool {
        let typing = self.typing.as_ref().map(|(which, _)| *which);
        self.finish(state);
        let read = if self.time.is_empty() {
            Some((state.length(), String::new()))
        } else {
            time::read(&self.time)
        };
        let Some((length, name)) = read else {
            self.begin(Which::Time, state);
            return false;
        };
        let name = if name.is_empty() {
            self.name.clone()
        } else {
            name
        };
        let started = state.start(length, &name, now.at).is_some();
        if started {
            (self.time, self.name) = Default::default();
        } else if let Some(which) = typing {
            self.begin(which, state);
        }
        started
    }

    /// Keeps what's in the editor and closes it, unless its time can't be one. True if the state is another.
    fn save(&mut self, state: &mut State, now: Now) -> bool {
        self.finish(state);
        let Some(draft) = &self.draft else {
            return false;
        };
        let Some(at) = read_time(&draft.time) else {
            self.begin(Which::EventTime, state);
            return false;
        };
        let title = match draft.title.trim() {
            "" => "Event".into(),
            title => title.into(),
        };
        let event = Own {
            id: draft.id,
            title,
            day: draft.day,
            at,
            repeat: draft.repeat,
            color: draft.color,
        };
        state.keep_event(event, now.at);
        self.draft = None;
        true
    }

    /// Closes the editor without keeping anything.
    fn drop_draft(&mut self) {
        let of_draft =
            |(which, _): &(Which, Field)| matches!(which, Which::EventTitle | Which::EventTime);
        if self.typing.as_ref().is_some_and(of_draft) {
            self.typing = None;
        }
        self.draft = None;
    }

    pub fn act(&mut self, does: Do, state: &mut State, now: Now, like: &Home) -> Done {
        // A click anywhere else is done with what's typed.
        let mut changed = match does {
            // These go on with what's typed.
            Do::Type(_) | Do::Start | Do::MoveEvent(_) | Do::SetRepeat(_) | Do::SetColor(_) => {
                false
            }
            _ => self.finish(state),
        };
        if !matches!(
            does,
            Do::Undo | Do::Delete(_) | Do::DeleteDone | Do::Type(_)
        ) {
            self.deleted.clear();
        }
        if !matches!(does, Do::UndoEvent) {
            self.gone = None;
        }
        let deleted = |gone: Deleted, desk: &mut Self| {
            let any = !gone.is_empty();
            if any {
                desk.deleted = gone;
            }
            any
        };
        changed |= match does {
            Do::Type(which) => self.begin(which, state),
            Do::Preset(minutes) => {
                let name = std::mem::take(&mut self.name);
                let started = state.start(i64::from(minutes) * time::MINUTE, &name, now.at);
                (self.time, self.wrong) = (String::new(), false);
                started.is_some()
            }
            Do::Start => self.start(state, now),
            Do::Pause(id) => {
                state.pause(id, now.at);
                true
            }
            Do::More(id) => {
                state.a_minute_more(id, now.at);
                true
            }
            Do::End(id) => {
                state.end(id);
                true
            }
            Do::Focus => {
                state.focus(now, like);
                true
            }
            Do::PauseFocus => {
                state.pause_focus(now);
                true
            }
            Do::Skip => {
                state.skip(now, like);
                true
            }
            Do::StopFocus => {
                state.stop_focus(now);
                true
            }
            Do::Tick(id) => {
                state.tick(id);
                true
            }
            Do::Delete(id) => deleted(state.delete(id), self),
            Do::DeleteDone => deleted(state.delete_done(), self),
            Do::Undo => {
                let gone = std::mem::take(&mut self.deleted);
                let any = !gone.is_empty();
                state.put_back(gone);
                any
            }
            Do::Unfold => {
                self.unfolded = !self.unfolded;
                false
            }
            Do::NewEvent(day) => {
                self.drop_draft();
                self.draft = Some(Draft {
                    day,
                    ..Draft::default()
                });
                self.begin(Which::EventTitle, state);
                false
            }
            Do::OpenEvent(id) => {
                self.drop_draft();
                self.draft = state.event(id).map(|event| Draft {
                    id,
                    day: event.day,
                    title: event.title.clone(),
                    time: event
                        .at
                        .map_or_else(String::new, |at| format!("{:02}:{:02}", at / 60, at % 60)),
                    repeat: event.repeat,
                    color: event.color,
                    wrong: false,
                });
                false
            }
            Do::MoveEvent(day) => {
                if let Some(draft) = &mut self.draft {
                    draft.day = day;
                }
                false
            }
            Do::SetRepeat(repeat) => {
                if let Some(draft) = &mut self.draft {
                    draft.repeat = repeat;
                }
                false
            }
            Do::SetColor(color) => {
                if let Some(draft) = &mut self.draft {
                    draft.color = color;
                }
                false
            }
            Do::SaveEvent => self.save(state, now),
            Do::CancelEvent => {
                self.drop_draft();
                false
            }
            Do::DeleteEvent => {
                let id = self.draft.as_ref().map_or(0, |draft| draft.id);
                self.drop_draft();
                self.gone = state.delete_event(id);
                self.gone.is_some()
            }
            Do::UndoEvent => {
                let gone = self.gone.take();
                let any = gone.is_some();
                state.events.extend(gone);
                any
            }
        };
        Done {
            changed,
            ..Done::default()
        }
    }

    /// The next length by the wheel or an arrow.
    pub fn step(&mut self, up: bool, state: &State) {
        let text = self.text(Which::Time, state);
        let from = time::read(&text).map_or(state.length(), |(length, _)| length);
        let text = time::clock(time::step(from, up));
        self.wrong = false;
        match &mut self.typing {
            Some((Which::Time, field)) => {
                *field = Field::with(&text, NAME);
                field.select_all();
            }
            _ => self.time = text,
        }
    }

    /// Typed, or pasted.
    pub fn insert(&mut self, text: &str) {
        if let Some((which, field)) = &mut self.typing {
            field.insert(text);
            self.wrong &= *which != Which::Time;
        }
    }

    /// A key while something is typed.
    pub fn key(&mut self, key: field::Key, state: &mut State, now: Now) -> Done {
        let mut done = Done::default();
        let Some((which, field)) = &mut self.typing else {
            return done;
        };
        let which = *which;
        match key {
            field::Key::Edit(edit, extends) => {
                field.go(edit, extends);
                self.wrong &= which != Which::Time;
            }
            field::Key::All => field.select_all(),
            field::Key::Copy | field::Key::Cut => done.copies = !field.selected().is_empty(),
            field::Key::Paste => done.pastes = true,
            field::Key::Enter => match which {
                Which::Time | Which::Name => {
                    done.changed = self.start(state, now);
                }
                Which::Add => {
                    done.changed = state.add(&field.text, now.at);
                    if done.changed {
                        // For the next one.
                        *field = Field::with("", todo::LONGEST);
                    }
                }
                Which::Todo(_) => done.changed = self.finish(state),
                Which::EventTitle | Which::EventTime => done.changed = self.save(state, now),
            },
            // The one in the list stays as it was.
            field::Key::Escape => match which {
                Which::Todo(_) => self.typing = None,
                Which::EventTitle | Which::EventTime => self.drop_draft(),
                _ => done.changed = self.finish(state),
            },
            field::Key::Tab => done.changed = self.finish(state),
        }
        done
    }

    /// It's closing, or someone went elsewhere. True if something has to be kept.
    pub fn leave(&mut self, state: &mut State) -> bool {
        self.held = None;
        self.deleted.clear();
        self.gone = None;
        self.finish(state)
    }

    /// Lets go of what's dragged, where it would go if it `stays`.
    pub fn drop_held(&mut self, stays: bool, state: &mut State) -> bool {
        let held = self.held.take().filter(|_| stays);
        held.is_some_and(|(id, to)| state.arrange(id, to))
    }
}

/// What the keys and the middle button do to what the pill shows: pauses it, goes on, or has it seen.
pub fn toggle(state: &mut State, key: Key, now: Now, like: &Home) {
    match key {
        Key::Timer(id) => match state.timer(id).map(|timer| timer.run) {
            Some(super::Run::Ended(_)) => state.end(id),
            _ => state.pause(id, now.at),
        },
        Key::Focus => match state.focus.map(|focus| focus.run) {
            Some(super::Run::Ended(_)) if state.over.is_some() => state.over = None,
            Some(super::Run::Ended(_)) => state.focus(now, like),
            _ if state.over.is_some() => state.over = None,
            _ => state.pause_focus(now),
        },
        Key::Event(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        field::Edit,
        home::{Run, time::MINUTE},
    };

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
}
