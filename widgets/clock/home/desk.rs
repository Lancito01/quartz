//! The panel while it's open: what's typed in it, what's unfolded, and what each click and key does to the rest.

use super::{
    Home, Key, NAME, Now, Own, Repeat, State,
    own::{self, read_time},
    time, todo,
    todo::Deleted,
};
use quartz_widget::{
    Day,
    field::{self, Field},
};
use serde::{Deserialize, Serialize};

/// Where something can be typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    /// Puts a day of the week among those of a weekly event, or takes it out.
    SetWeekday(u8),
    SetColor(u8),
    SaveEvent,
    CancelEvent,
    DeleteEvent,
    UndoEvent,
}

/// The bit of the day of the week a day is.
fn weekday_of(day: i64) -> u8 {
    1 << Day::from_number(day).weekday()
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
    /// The days of the week it's on if it's weekly, as `Own` has them. At least one.
    pub days: u8,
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
            days: if draft.repeat == Repeat::Weekly { draft.days } else { 0 },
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
            Do::Type(_) | Do::Start | Do::MoveEvent(_) | Do::SetRepeat(_) | Do::SetWeekday(_) | Do::SetColor(_) => {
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
                    days: weekday_of(day),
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
                    days: if event.days == 0 { weekday_of(event.day) } else { event.days },
                    color: event.color,
                    wrong: false,
                });
                false
            }
            Do::MoveEvent(day) => {
                if let Some(draft) = &mut self.draft {
                    // A choice of only the old day goes along with it.
                    if draft.days == weekday_of(draft.day) {
                        draft.days = weekday_of(day);
                    }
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
            Do::SetWeekday(day) => {
                if let Some(draft) = &mut self.draft {
                    let days = draft.days ^ (1 << day.min(6));
                    // One at least stays.
                    if days != 0 {
                        draft.days = days;
                    }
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

