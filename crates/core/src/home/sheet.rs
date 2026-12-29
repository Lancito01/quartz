//! What's on the panel.

use super::{Desk, Do, Focus, Home, Now, Phase, Run, State, Timer, Todo, Which, time};
use crate::{
    capture::{User, is_quiet},
    flyout::{Act, Ink, Look, Part, Plate, Role, Sheet, Sign},
    lay::{APART, BIG, Column, NEAR, PAD, SMALL, bold, part, press, text},
    media::Players,
    panel::Rect,
};

/// Lengths by the font size: a line to type in, one of the list, a button, and a thin line of progress.
const FIELD: f32 = 2.3;
const ROW: f32 = 2.2;
const BUTTON: f32 = 2.1;
const METER: f32 = 0.32;
/// In minutes.
const PRESETS: [u16; 6] = [1, 5, 10, 15, 30, 60];

pub struct Shown<'a> {
    pub state: &'a State,
    pub desk: &'a Desk,
    pub like: &'a Home,
    pub now: Now,
    pub rem: f32,
    /// The players, and the app of the one on the bar.
    pub player: Option<(&'a Players, &'a str)>,
    /// Who uses a microphone or a camera.
    pub capture: &'a [User],
}

/// The name of the row of one of the list, which all of its parts start with.
pub fn row_of(id: u64) -> String {
    format!("todo {id}")
}

/// Which one of the list a part is of.
pub fn todo_of(part: &str) -> Option<u64> {
    part.strip_prefix("todo ")?.split(' ').next()?.parse().ok()
}

fn act(does: Do) -> Option<Act> {
    Some(Act::Home(does))
}

impl Do {
    /// What a button that only shows a sign does.
    pub fn tip(self, part: &Part) -> Option<&str> {
        /// About as many letters as there's room for.
        const FITS: usize = 34;
        let paused = matches!(
            part.look,
            Look::Round {
                sign: Sign::Play,
                ..
            }
        );
        Some(match self {
            Self::Start => "Start",
            Self::Pause(_)
                if matches!(
                    part.look,
                    Look::Round {
                        sign: Sign::Restart,
                        ..
                    }
                ) =>
            {
                "Again"
            }
            Self::Pause(_) if paused => "Go on",
            Self::Pause(_) | Self::PauseFocus => "Pause",
            Self::More(_) => "One minute more",
            Self::End(_) => "Remove",
            Self::Focus => "Start",
            Self::Skip => "Skip to what's next",
            Self::StopFocus => "Stop",
            Self::Tick(_) => match part.role {
                Role::Toggle(true) => "Not done after all",
                _ => "Done",
            },
            Self::Delete(_) => "Delete",
            Self::SetColor(_) => &part.name,
            Self::Type(Which::Todo(_)) if part.name.chars().count() > FITS => &part.name,
            _ => return None,
        })
    }
}

/// From the right end of a tile, one after another.
struct Buttons {
    end: f32,
    middle: f32,
}

impl Buttons {
    fn put(
        &mut self,
        column: &mut Column,
        id: &str,
        sign: Sign,
        plate: Plate,
        name: String,
        does: Do,
    ) {
        let size = BUTTON * column.rem;
        let rect = Rect::new(self.end - size, self.middle - size / 2.0, size, size);
        column.put(Part {
            name,
            role: Role::Button,
            act: act(does),
            ..part(id, rect, Look::Round { sign, plate })
        });
        self.end = rect.x - 0.25 * column.rem;
    }
}

impl Shown<'_> {
    /// The list, if it's wanted.
    pub fn list_sheet(&self) -> Option<Sheet> {
        self.like.todo.then(|| {
            let mut column = Column::new(self.rem);
            column.heading("To-do");
            self.todos(&mut column);
            column.apart();
            column.end()
        })
    }

    /// Everything else. None without anything on it.
    pub fn sheet(&self) -> Option<Sheet> {
        let mut column = Column::new(self.rem);
        let mut any = !self.capture.is_empty();
        if any {
            self.users(&mut column);
        }
        if let Some((players, app)) = self.player.filter(|_| self.like.player) {
            any |= players.small(&mut column, app);
        }
        for (on, title, fill) in [
            (
                self.like.timer,
                "Timers",
                Self::timers as fn(&Self, &mut Column),
            ),
            (self.like.focus, "Focus", Self::focus),
        ] {
            if on {
                column.heading(title);
                fill(self, &mut column);
                column.apart();
                any = true;
            }
        }
        any.then(|| column.end())
    }

    /// Who listens or looks, and whether the bar says so.
    fn users(&self, column: &mut Column) {
        let rem = self.rem;
        column.heading("In use");
        for user in self.capture {
            let said = !is_quiet(user, &self.like.capture_quiet);
            let id = format!("user {}", user.file);
            let tile = column.tile(3.3 * rem, NEAR);
            column.put(part(&format!("{id} tile"), tile, Look::Tile { lit: false }));
            let size = BUTTON * rem;
            let middle = tile.y + tile.height / 2.0;
            let button = Rect::new(
                tile.end() - PAD * rem - size,
                middle - size / 2.0,
                size,
                size,
            );
            let x = tile.x + PAD * rem;
            let wide = button.x - 0.5 * rem - x;
            column.put(Part {
                name: format!("{}, {}", user.name, user.uses()),
                role: Role::Text,
                ..part(
                    &format!("{id} name"),
                    Rect::new(x, middle - 1.35 * rem, wide, 1.45 * rem),
                    bold(&user.name, rem, Ink::Text),
                )
            });
            let uses = match said {
                true => user.uses().to_owned(),
                false => format!("{}, not on the bar", user.uses()),
            };
            column.put(part(
                &format!("{id} uses"),
                Rect::new(x, middle + 0.1 * rem, wide, 1.25 * rem),
                text(&uses, SMALL * rem, Ink::Quiet),
            ));
            column.put(Part {
                name: format!("Show on the bar: {}", user.name),
                role: Role::Toggle(said),
                act: Some(Act::Quiet(user.file.clone())),
                ..part(
                    &format!("{id} said"),
                    button,
                    Look::Round {
                        sign: if said { Sign::Close } else { Sign::Add },
                        plate: Plate::Bare,
                    },
                )
            });
        }
        column.apart();
    }

    fn field(
        &self,
        column: &mut Column,
        id: &str,
        rect: Rect,
        which: Which,
        name: &str,
        hint: &str,
    ) {
        let text = self.desk.text(which, self.state);
        column.put(Part {
            name: name.into(),
            role: Role::Edit(text.clone()),
            act: act(Do::Type(which)),
            ..part(
                id,
                rect,
                Look::Field {
                    text,
                    hint: hint.into(),
                    size: self.rem,
                    caret: self.desk.caret(which),
                    wrong: which == Which::Time && self.desk.wrong,
                },
            )
        });
    }

    fn timers(&self, column: &mut Column) {
        let (rem, pad) = (self.rem, PAD * self.rem);
        let chip = 1.9 * rem;
        let tile = column.tile(2.0 * pad + chip + 0.6 * rem + FIELD * rem, NEAR);
        column.put(part("timer tile", tile, Look::Tile { lit: false }));
        let inside = tile.width - 2.0 * pad;
        let gap = 0.35 * rem;
        let wide = (inside - gap * (PRESETS.len() - 1) as f32) / PRESETS.len() as f32;
        for (at, minutes) in PRESETS.into_iter().enumerate() {
            let label = time::words(i64::from(minutes) * time::MINUTE);
            let rect = Rect::new(
                tile.x + pad + at as f32 * (wide + gap),
                tile.y + pad,
                wide,
                chip,
            );
            column.put(Part {
                name: format!("Start a timer of {label}"),
                role: Role::Button,
                act: act(Do::Preset(minutes)),
                ..part(
                    &format!("preset {minutes}"),
                    rect,
                    Look::Button {
                        sign: None,
                        label,
                        lit: None,
                    },
                )
            });
        }
        let y = tile.y + pad + chip + 0.6 * rem;
        let high = FIELD * rem;
        let time = Rect::new(tile.x + pad, y, 6.4 * rem, high);
        self.field(
            column,
            "timer time",
            time,
            Which::Time,
            "How long, as 5, 1:30 or 90s",
            "5:00",
        );
        let x = time.end() + gap;
        let end = tile.end() - pad - high - gap;
        self.field(
            column,
            "timer name",
            Rect::new(x, y, end - x, high),
            Which::Name,
            "Name of the timer",
            "Name",
        );
        column.put(Part {
            name: "Start the timer".into(),
            role: Role::Button,
            act: act(Do::Start),
            ..part(
                "timer start",
                Rect::new(end + gap, y, high, high),
                Look::Round {
                    sign: Sign::Play,
                    plate: Plate::Solid,
                },
            )
        });
        for timer in &self.state.timers {
            self.timer(column, timer);
        }
    }

    /// What something runs for, how long still and how far that is, with room for buttons at the right.
    fn running(
        &self,
        column: &mut Column,
        id: &str,
        title: &str,
        (run, length): (Run, i64),
        lit: bool,
    ) -> (Rect, Buttons) {
        let rem = self.rem;
        let tile = column.tile(4.3 * rem, NEAR);
        column.put(part(&format!("{id} tile"), tile, Look::Tile { lit }));
        let x = tile.x + PAD * rem;
        let buttons = Buttons {
            end: tile.end() - PAD * rem,
            middle: tile.y + 1.75 * rem,
        };
        let wide = tile.width - 2.0 * PAD * rem - 4.0 * BUTTON * rem;
        // On what's lit only this is sure to be read.
        let ink = if lit { Ink::Text } else { Ink::Quiet };
        let over = Rect::new(x, tile.y + 0.45 * rem, wide, 1.3 * rem);
        column.put(part(
            &format!("{id} title"),
            over,
            text(title, SMALL * rem, ink),
        ));
        let left = time::clock(run.left(self.now.at));
        let ink = if matches!(run, Run::Left(_)) {
            Ink::Quiet
        } else {
            Ink::Text
        };
        column.put(Part {
            name: format!("{title}, {left}"),
            role: Role::Text,
            ..part(
                &format!("{id} left"),
                Rect::new(x, over.bottom(), wide, 1.9 * rem),
                bold(&left, BIG * rem, if lit { Ink::Text } else { ink }),
            )
        });
        let left = time::seconds(run.left(self.now.at)) * time::SECOND;
        let rect = Rect::new(
            x,
            tile.bottom() - 0.6 * rem,
            tile.width - 2.0 * PAD * rem,
            METER * rem,
        );
        let share = (1.0 - left as f32 / length.max(1) as f32).clamp(0.0, 1.0);
        column.put(part(
            &format!("{id} meter"),
            rect,
            Look::Meter {
                share,
                ink: Ink::Accent,
            },
        ));
        (tile, buttons)
    }

    fn timer(&self, column: &mut Column, timer: &Timer) {
        let id = format!("timer {}", timer.id);
        let ended = matches!(timer.run, Run::Ended(_));
        let title = match timer.run {
            Run::Ended(at) => {
                let ago = (self.now.at - at).max(0) / time::MINUTE;
                match ago {
                    0 => format!("{} is over", timer.title()),
                    ..60 => format!("{} ended {ago} min ago", timer.title()),
                    _ => format!("{} ended {} h ago", timer.title(), ago / 60),
                }
            }
            _ => timer.title().into(),
        };
        let (_, mut buttons) = self.running(column, &id, &title, (timer.run, timer.length), ended);
        let mut put = |name: &str, sign, plate, said: &str, does| {
            let said = format!("{said}: {}", timer.title());
            buttons.put(column, &format!("{id} {name}"), sign, plate, said, does);
        };
        put("end", Sign::Close, Plate::Bare, "Remove", Do::End(timer.id));
        put(
            "more",
            Sign::Add,
            Plate::Bare,
            "One minute more",
            Do::More(timer.id),
        );
        let (sign, said) = match timer.run {
            Run::Ends(_) => (Sign::Pause, "Pause"),
            Run::Left(_) => (Sign::Play, "Go on"),
            Run::Ended(_) => (Sign::Restart, "Again"),
        };
        put("pause", sign, Plate::Soft, said, Do::Pause(timer.id));
    }

    fn focus(&self, column: &mut Column) {
        let rem = self.rem;
        let rounds = self.state.rounds(self.now);
        let worked = self.state.worked(self.now) / time::MINUTE * time::MINUTE;
        let today = match (worked, rounds) {
            (0, 0) => "Nothing yet today".into(),
            (_, 0) => format!("Today {}", time::words(worked)),
            (_, 1) => format!("Today {}, 1 round", time::words(worked)),
            _ => format!("Today {}, {rounds} rounds", time::words(worked)),
        };
        let minutes = |minutes: f32| (f64::from(minutes) * time::MINUTE as f64) as i64;
        let (rest, long) = (minutes(self.like.rest), minutes(self.like.long_rest));
        let work = minutes(self.like.work);
        let all = (self.like.rounds as u32).max(1);
        let (title, run, length) = match self.state.focus {
            None => (
                format!(
                    "{all} rounds, {} breaks, then {}",
                    time::words(rest),
                    time::words(long)
                ),
                Run::Left(work),
                work,
            ),
            Some(Focus {
                phase,
                round,
                run: Run::Ended(_),
                ..
            }) => {
                let next = if phase == Phase::LongBreak {
                    1
                } else {
                    round + 1
                };
                (
                    format!("Ready for round {next} of {all}"),
                    Run::Left(work),
                    work,
                )
            }
            Some(Focus {
                phase: Phase::Work,
                round,
                run,
                length,
                ..
            }) => (format!("Round {round} of {all}"), run, length),
            Some(Focus {
                phase, run, length, ..
            }) => (phase.title().into(), run, length),
        };
        let runs = self
            .state
            .focus
            .is_some_and(|focus| !matches!(focus.run, Run::Ended(_)));
        let lit = self.state.over.is_some();
        let (_, mut buttons) = self.running(column, "focus", &title, (run, length), lit);
        if self.state.focus.is_some() {
            buttons.put(
                column,
                "focus stop",
                Sign::Stop,
                Plate::Bare,
                "Stop focus".into(),
                Do::StopFocus,
            );
        }
        if runs {
            buttons.put(
                column,
                "focus skip",
                Sign::Skip,
                Plate::Bare,
                "Skip to what's next".into(),
                Do::Skip,
            );
        }
        let paused = matches!(run, Run::Left(_));
        let (sign, plate, name, does) = match (runs, paused) {
            (true, false) => (Sign::Pause, Plate::Soft, "Pause focus", Do::PauseFocus),
            (true, true) => (Sign::Play, Plate::Soft, "Go on with focus", Do::Focus),
            _ => (Sign::Play, Plate::Solid, "Start to focus", Do::Focus),
        };
        buttons.put(column, "focus start", sign, plate, name.into(), does);
        let line = column.tile(1.5 * rem, NEAR);
        let rect = Rect::new(
            line.x + 0.25 * rem,
            line.y,
            line.width - 0.5 * rem,
            line.height,
        );
        column.put(Part {
            name: today.clone(),
            role: Role::Text,
            ..part("focus today", rect, text(&today, SMALL * rem, Ink::Quiet))
        });
    }

    /// Those of one kind, with the one that's dragged where it would go.
    fn list(&self, done: bool) -> Vec<&Todo> {
        let mut all: Vec<_> = self
            .state
            .todos
            .iter()
            .filter(|todo| todo.done == done)
            .collect();
        if let Some((id, to)) = self.desk.held
            && let Some(at) = all.iter().position(|todo| todo.id == id)
        {
            let held = all.remove(at);
            all.insert(to.min(all.len()), held);
        }
        all
    }

    fn todos(&self, column: &mut Column) {
        let rem = self.rem;
        let (open, done) = (self.list(false), self.list(true));
        let undo = if self.desk.deleted.is_empty() {
            0.0
        } else {
            ROW
        };
        let fold = if done.is_empty() { 0.0 } else { ROW };
        let shown = if self.desk.unfolded { done.len() } else { 0 };
        let rows = ROW * (open.len() + shown) as f32;
        let around = 0.5;
        let more = if rows + undo + fold > 0.0 { 0.35 } else { 0.0 };
        let tile = column.tile(
            (2.0 * around + FIELD + more + undo + rows + fold) * rem,
            APART,
        );
        column.put(part("list tile", tile, Look::Tile { lit: false }));
        let line = |y: f32, high: f32| {
            Rect::new(
                tile.x + around * rem,
                y,
                tile.width - 2.0 * around * rem,
                high * rem,
            )
        };
        let mut y = tile.y + around * rem;
        self.field(
            column,
            "list add",
            line(y, FIELD),
            Which::Add,
            "New to-do",
            "Add something to do",
        );
        y += (FIELD + more) * rem;
        if let Some((_, first)) = self.desk.deleted.first() {
            let rect = line(y, ROW);
            let said = match self.desk.deleted.len() {
                1 => format!("Deleted: {}", first.text),
                count => format!("Deleted {count}"),
            };
            let button = 5.2 * rem;
            let words = Rect::new(
                rect.x + 0.5 * rem,
                y,
                rect.width - button - rem,
                rect.height,
            );
            column.put(Part {
                name: said.clone(),
                role: Role::Text,
                ..part("list deleted", words, text(&said, SMALL * rem, Ink::Quiet))
            });
            let tall = 1.7 * rem;
            let undo = Rect::new(
                rect.end() - button,
                y + (rect.height - tall) / 2.0,
                button,
                tall,
            );
            let look = Look::Button {
                sign: Some(Sign::Restart),
                label: "Undo".into(),
                lit: Some(Ink::Accent),
            };
            column.put(Part {
                name: "Undo deleting".into(),
                role: Role::Button,
                act: act(Do::Undo),
                ..part("list undo", undo, look)
            });
            y += ROW * rem;
        }
        for todo in open {
            self.todo(column, line(y, ROW), todo);
            y += ROW * rem;
        }
        if done.is_empty() {
            return;
        }
        let rect = line(y, ROW);
        let clear = 5.2 * rem;
        let head = Rect::new(
            rect.x,
            y,
            rect.width - if shown > 0 { clear + 0.3 * rem } else { 0.0 },
            rect.height,
        );
        let said = format!("Done {}", done.len());
        let size = 1.5 * rem;
        let sign = Rect::new(
            rect.x + 0.35 * rem,
            y + (rect.height - size) / 2.0,
            size,
            size,
        );
        let look = Look::Round {
            sign: Sign::Fold(self.desk.unfolded),
            plate: Plate::Bare,
        };
        column.put(part("list fold sign", sign, look));
        let words = Rect::new(
            sign.end() + 0.5 * rem,
            y,
            head.end() - sign.end() - 0.5 * rem,
            rect.height,
        );
        column.put(part(
            "list done",
            words,
            text(&said, SMALL * rem, Ink::Quiet),
        ));
        column.put(press(
            "list fold",
            head,
            head,
            rem,
            said,
            Role::Toggle(self.desk.unfolded),
            Act::Home(Do::Unfold),
        ));
        if shown > 0 {
            let tall = 1.7 * rem;
            let rect = Rect::new(
                rect.end() - clear,
                y + (rect.height - tall) / 2.0,
                clear,
                tall,
            );
            let look = Look::Button {
                sign: None,
                label: "Delete all".into(),
                lit: None,
            };
            column.put(Part {
                name: "Delete all that's done".into(),
                role: Role::Button,
                act: act(Do::DeleteDone),
                ..part("list clear", rect, look)
            });
            y += ROW * rem;
            for todo in done {
                self.todo(column, line(y, ROW), todo);
                y += ROW * rem;
            }
        }
    }

    fn todo(&self, column: &mut Column, rect: Rect, todo: &Todo) {
        let rem = self.rem;
        let row = row_of(todo.id);
        let size = 1.7 * rem;
        let y = rect.y + (rect.height - size) / 2.0;
        let tick = Rect::new(rect.x + 0.25 * rem, y, size, size);
        let delete = Rect::new(rect.end() - size - 0.15 * rem, y, size, size);
        let words = Rect::new(
            tick.end() + 0.2 * rem,
            rect.y + 0.1 * rem,
            delete.x - tick.end() - 0.3 * rem,
            rect.height - 0.2 * rem,
        );
        let which = Which::Todo(todo.id);
        // First, so that it's the first of the three to a screen reader as well.
        let look = Look::Round {
            sign: if todo.done { Sign::Done } else { Sign::Open },
            plate: Plate::Bare,
        };
        column.put(Part {
            name: todo.text.clone(),
            role: Role::Toggle(todo.done),
            act: act(Do::Tick(todo.id)),
            ..part(&format!("{row} tick"), tick, look)
        });
        if self.desk.caret(which).is_some() {
            self.field(
                column,
                &row,
                words,
                which,
                "Change the to-do",
                "Nothing left: Enter deletes it",
            );
        } else {
            let look = Look::Row {
                text: todo.text.clone(),
                size: rem,
                ink: if todo.done { Ink::Quiet } else { Ink::Text },
            };
            column.put(Part {
                name: todo.text.clone(),
                role: Role::Button,
                act: act(Do::Type(which)),
                ..part(&row, words, look)
            });
        }
        column.put(Part {
            name: format!("Delete {}", todo.text),
            role: Role::Button,
            act: act(Do::Delete(todo.id)),
            ..part(
                &format!("{row} delete"),
                delete,
                Look::Round {
                    sign: Sign::Close,
                    plate: Plate::Bare,
                },
            )
        });
    }

    /// Which place among its like one of the list has with its middle at `y`.
    pub fn place_at(&self, sheet: &Sheet, id: u64, y: f32) -> usize {
        let Some(todo) = self.state.todo(id) else {
            return 0;
        };
        let alike = self.list(todo.done);
        let first = alike
            .first()
            .and_then(|first| sheet.find(&row_of(first.id)));
        let top = first.map_or(0.0, |first| first.rect.y - 0.1 * self.rem);
        let at = ((y - top) / (ROW * self.rem)).floor().max(0.0) as usize;
        at.min(alike.len().saturating_sub(1))
    }
}

/// A text for a tip, in lines that are short enough to read.
pub fn wrap(text: &str) -> String {
    const WIDE: usize = 56;
    let mut all = String::new();
    let mut wide = 0;
    for word in text.split_inclusive(' ') {
        let long = word.chars().count();
        if wide > 0 && wide + long > WIDE {
            all.push('\n');
            wide = 0;
        }
        for letter in word.chars() {
            if wide == WIDE {
                all.push('\n');
                wide = 0;
            }
            all.push(letter);
            wide += 1;
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{home::time::MINUTE, media::Player};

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
        let players = Players::default();
        let shown = Shown {
            state,
            desk,
            like,
            now: NOW,
            rem: 14.0,
            player: Some((&players, "none")),
            capture: &[],
        };
        // As on a narrow monitor.
        match (shown.sheet(), shown.list_sheet()) {
            (Some(one), Some(two)) => Some(crate::lay::together(one, two, 14.0, 0.0)),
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
        let song = Player {
            id: "p".into(),
            app: "app".into(),
            title: "Song".into(),
            next: true,
            ..Player::default()
        };
        let mut players = Players::default();
        players.take(vec![song], None);
        let like = like(false, false, false);
        let shown = Shown {
            state: &state,
            desk: &desk,
            like: &like,
            now: NOW,
            rem: 14.0,
            player: Some((&players, "app")),
            capture: &[],
        };
        let sheet = shown.sheet().unwrap();
        assert!(
            sheet.find("p play").is_some()
                && sheet.find("p next").is_some()
                && sheet.find("p previous").is_none()
        );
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
                player: None,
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
}
