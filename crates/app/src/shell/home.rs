//! Timers, focus and the to-do list: when what runs ends, who's told, what's done on the panel and by keys, and the file it's
//! all kept in. What someone wrote there is never logged nor in the status.

use super::{App, Event, PRETENDING, flyouts::quiet};
use crate::power::is_real;
use crate::{
    clipboard,
    flyout::{Ask, Flyout, Input},
    front::{self, Waiting},
    outside::Outside,
    parts::Pictures,
    shell::held,
    typing,
};
use quartz_core::{
    chime::Chime,
    events, field,
    flyout::{Act, Kind, Role, Sheet},
    home::{
        Desk, Do, End, Key, Now, Own, Pill, Run, State, Which,
        desk::{self, Done},
        sheet::{Shown, row_of, todo_of, wrap},
        store, time,
    },
    keys::{Combo, Shortcut},
    lay,
    layout::Hit,
    settings::Item,
    tray::Nudge,
};
use quartz_platform::{chime, clock};
use serde_json::{Map, Value, json};
use std::{io::Read, path::PathBuf};
use windows::Win32::{
    Foundation::{HWND, POINT},
    UI::{
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::{GetForegroundWindow, KillTimer, SetTimer, WHEEL_DELTA},
    },
};
use windows_core::Result;

/// Something ends, or a second of it is over that someone sees.
pub const NEXT: usize = 18;

/// Set by this much, the clock was set, and didn't only go a little wrong.
const SET: i64 = 2000;
/// What ended or began longer ago than this makes no sound, in seconds.
const FRESH: i64 = 60;
/// What ended longer ago is told with the time.
const LONG_AGO: i64 = 60_000;
/// How long until the file is tried again that couldn't be written.
const AGAIN: i64 = 3000;

#[derive(Default)]
pub struct AtHome {
    state: State,
    desk: Desk,
    /// The one of the pill that someone turned to.
    turned: Option<Key>,
    /// The file as it was read or written last: its text, what that says, and what of it isn't known here.
    text: String,
    base: State,
    more: Map<String, Value>,
    /// Something in the file can't be read, so it's kept before it's replaced.
    wrong: bool,
    /// The state has to be written, which failed.
    behind: bool,
    /// The time and how long the PC was on when that was looked at last.
    clock: Option<(i64, i64)>,
    /// What ended that couldn't be told yet, and what was told last.
    owed: Vec<End>,
    said: Option<String>,
    /// What sounded, and until when the calendars were looked at for that.
    sounded: Vec<Chime>,
    heard: Option<i64>,
    /// While the panel is there without the focus.
    outside: Option<Outside>,
    /// A key opened it, so it has the focus as long as it's there.
    keyed: bool,
    /// It just gave the focus back, which isn't someone going elsewhere.
    gave_back: bool,
    /// The space that started to type isn't meant to be typed.
    skips_space: bool,
}

fn now() -> Now {
    let (day, midnight) = clock::today();
    Now {
        at: clock::unix_ms(),
        day,
        midnight,
    }
}

impl App {
    fn read_home(&self) -> std::io::Result<String> {
        let file = match std::fs::File::open(self.files.at_home()) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(String::new()),
            file => file?,
        };
        let mut bytes = Vec::new();
        file.take(store::LARGEST as u64 + 1)
            .read_to_end(&mut bytes)?;
        // One that's too large isn't ours, and as wrong as any other.
        bytes.truncate(store::LARGEST);
        Ok(String::from_utf8(bytes).unwrap_or_else(|_| "?".into()))
    }

    pub(super) fn start_home(&mut self) {
        let text = match self.read_home() {
            Ok(text) => text,
            Err(error) => {
                self.files.log(&format!("home.json can't be read: {error}"));
                // Whatever it says has to be read before it's replaced.
                "?".into()
            }
        };
        let read = store::read(&text);
        if !read.whole {
            self.files
                .log("home.json: something in it can't be read, so the file is kept when a new one is written");
        }
        let home = &mut self.at_home;
        (home.wrong, home.text, home.more) = (!read.whole, text, read.more);
        home.base = read.state.clone();
        home.state = read.state;
        home.state.settle(clock::unix_ms());
        self.look_home();
    }

    /// The file may have been changed by someone else.
    pub(super) fn home_written(&mut self) -> bool {
        let Ok(text) = self.read_home() else {
            return false;
        };
        if text == self.at_home.text || text.is_empty() {
            return false;
        }
        let read = store::read(&text);
        // It may be half written. If that's all there will be, it's kept once ours is written.
        if !read.whole {
            return false;
        }
        self.join(text, read);
        self.look_home();
        if self.at_home.state != self.at_home.base {
            self.save_home();
        }
        true
    }

    fn join(&mut self, text: String, read: store::Read) {
        let home = &mut self.at_home;
        home.state = store::merged(&home.base, &home.state, &read.state);
        home.state.settle(clock::unix_ms());
        (home.base, home.more, home.text) = (read.state, read.more, text);
        home.wrong = false;
        self.files
            .log("home.json was changed by another program, and both changes are kept");
    }

    fn save_home(&mut self) {
        if let Err(error) = self.write_home() {
            if !self.at_home.behind {
                self.files
                    .log(&format!("home.json can't be written: {error}"));
            }
            self.at_home.behind = true;
        }
    }

    fn write_home(&mut self) -> std::io::Result<()> {
        let there = self.read_home()?;
        if there != self.at_home.text {
            let read = store::read(&there);
            if read.whole && !there.is_empty() {
                self.join(there, read);
            } else {
                self.at_home.wrong = !read.whole;
            }
        }
        let path = self.files.at_home();
        if self.at_home.wrong {
            let kept = |number: u32| -> PathBuf {
                path.with_file_name(format!("home.json.wrong-{number}"))
            };
            let free = (1..1000).map(kept).find(|path| !path.exists());
            let free = free.ok_or_else(|| std::io::Error::other("too many wrong ones are kept"))?;
            std::fs::copy(&path, &free)?;
            let name = free.file_name().unwrap_or_default().to_string_lossy();
            self.files.log(&format!(
                "home.json couldn't be read, and is kept as {name}"
            ));
            self.at_home.wrong = false;
        }
        let home = &mut self.at_home;
        let text = store::write(&home.state, &home.more);
        // Two programs don't write the same one.
        let new = path.with_file_name(format!("home.json.new-{}", std::process::id()));
        let written = std::fs::write(&new, &text).and_then(|()| std::fs::rename(&new, &path));
        if written.is_err() {
            _ = std::fs::remove_file(&new);
        }
        written?;
        (home.text, home.base, home.behind) = (text, home.state.clone(), false);
        Ok(())
    }

    pub(super) fn own_events(&self) -> &[Own] {
        &self.at_home.state.events
    }

    pub(super) fn own_editor(&self) -> (&Desk, &State) {
        (&self.at_home.desk, &self.at_home.state)
    }

    /// Ends what's over by now, and tells it. Gives whether anything did.
    pub(super) fn look_home(&mut self) -> bool {
        let (now, up) = (now(), clock::uptime());
        let home = &mut self.at_home;
        let mut changed = false;
        if let Some((then, before)) = home.clock.replace((now.at, up)) {
            let by = (now.at - then) - (up - before);
            if by.abs() > SET && home.state.next_end().is_some() {
                home.state.shift(by);
                changed = true;
            }
        }
        let ends = home.state.look(now, &self.settings.home);
        changed |= !ends.is_empty();
        // Not for what ended while the PC slept, or before the bar was started.
        if ends.iter().any(|end| now.at - end.at < FRESH * 1000) {
            self.sound(Chime::Ended);
        }
        let home = &mut self.at_home;
        home.owed.extend(ends);
        if changed || home.behind {
            self.save_home();
        }
        self.tell_ends();
        changed
    }

    /// In a test it's only written down.
    fn sound(&mut self, chime: Chime) {
        if !self.settings.home.sound {
            return;
        }
        if is_real() {
            chime::play(chime);
        } else {
            self.at_home.sounded.push(chime);
        }
    }

    /// Says beside a bar what ended, unless a game or a video fills the monitor. Then it's said once it's gone.
    pub(super) fn tell_ends(&mut self) {
        // The panel says it itself.
        if self.is_home_open() {
            self.at_home.owed.clear();
        }
        if self.at_home.owed.is_empty() || self.hidden {
            return;
        }
        let near = self.near_pointer();
        let free = |at: &usize| {
            let (_, front) = front::look(self.strips[*at].screen.rect, false);
            // For tests, whatever whoever uses the PC has in front doesn't matter.
            PRETENDING.get() || !front.exclusive && (front.shell_or_ours || !front.fills_monitor)
        };
        let Some(at) = near.into_iter().chain(0..self.strips.len()).find(free) else {
            return;
        };
        let owed = std::mem::take(&mut self.at_home.owed);
        let now = clock::unix_ms();
        // The last few are enough, with the pill for the rest.
        let lines = owed.iter().rev().take(4).rev().map(|end| {
            if now - end.at < LONG_AGO {
                return end.words.clone();
            }
            let when = clock::moment(end.at / 1000, self.settings.clock.use24h);
            format!("{} ({when})", end.words)
        });
        let text = lines.collect::<Vec<_>>().join("\n");
        self.at_home.said = Some(text.clone());
        self.try_flyout(|app| app.say(Item::Clock, at, text));
    }

    fn is_home_open(&self) -> bool {
        self.open_flyout()
            .is_some_and(|open| open.kind == Kind::Home)
    }

    /// Puts what runs on the bar, and wakes up again when something that's seen is different.
    pub(super) fn go_on_home(&mut self) -> bool {
        let now = clock::unix_ms();
        let events = self.events_at_home();
        if let Some((all, here)) = &events {
            let before = self.at_home.heard.replace(*here).unwrap_or(*here);
            let since = before.max(here - FRESH);
            if events::begins(all, since, *here) {
                self.sound(Chime::Begins);
            }
        }
        let events = events.as_ref().map(|(all, here)| (&all[..], *here));
        let home = &mut self.at_home;
        let pill = home.state.pill(now, home.turned);
        // What someone started goes first.
        let pill = pill.or_else(|| {
            let (all, here) = events?;
            let (entry, minutes) = events::soon(all, here)?;
            Some(Pill::event(entry.start, &entry.title, minutes))
        });
        let soon = events.and_then(|(all, here)| events::changes(all, here));
        let phase = home.state.focus.map(|focus| focus.phase);
        let next = pill.clone().map(|pill| (pill, phase));
        let changed = next != self.state.home;
        self.state.home = next;
        let open = self.is_home_open();
        let state = &self.at_home.state;
        let second = match &pill {
            _ if open => state.next_second(now, None),
            Some(pill) if self.on_a_bar(Item::Clock) => state.next_second(now, Some(pill.key)),
            _ => None,
        };
        let again = (self.at_home.behind).then_some(now + AGAIN);
        let next = [
            state.next_end(),
            second,
            again,
            soon.map(|wait| now + wait * 1000),
        ]
        .into_iter()
        .flatten()
        .min();
        unsafe {
            match next {
                Some(at) => {
                    // A moment more, as it would be too early otherwise.
                    let wait = (at - now).clamp(0, i64::from(i32::MAX) - 10) as u32 + 5;
                    _ = SetTimer(Some(self.window), NEXT, wait, None);
                }
                None => _ = KillTimer(Some(self.window), NEXT),
            }
        }
        changed
    }

    /// `NEXT` came. Gives whether more than the numbers is different.
    pub(super) fn home_turn(&mut self) -> Result<bool> {
        let ended = self.look_home();
        let widest = |app: &Self| {
            let pill = app.state.home.as_ref().map(|(pill, _)| pill);
            pill.map(|pill| (pill.key, pill.widest.clone(), pill.title.clone()))
        };
        let before = widest(self);
        self.go_on_home();
        if ended || widest(self) != before {
            return Ok(true);
        }
        for strip in &mut self.strips {
            strip.bar.advance(Item::Clock, &self.state, &strip.here)?;
        }
        Ok(false)
    }

    /// What was done has to be kept and shown.
    fn home_done(&mut self, done: Done) {
        if done.copies || done.pastes {
            return;
        }
        if done.changed {
            self.save_home();
        }
    }

    pub(super) fn home_shortcut(&mut self, shortcut: Shortcut) {
        self.look_home();
        let (now, like) = (now(), &self.settings.home);
        let home = &mut self.at_home;
        match shortcut {
            Shortcut::ToggleTimer => {
                let shown = home.state.pill(now.at, home.turned).map(|pill| pill.key);
                let timer = |key: &Key| matches!(key, Key::Timer(_));
                let first = || home.state.pills(now.at).into_iter().map(|pill| pill.key);
                match shown.filter(timer).or_else(|| first().find(timer)) {
                    Some(key) => desk::toggle(&mut home.state, key, now, like),
                    None => {
                        let length = home.state.length();
                        home.state.start(length, "", now.at);
                    }
                }
            }
            _ => match home.state.focus.map(|focus| focus.run) {
                Some(Run::Ends(_) | Run::Left(_)) => home.state.stop_focus(now),
                _ => home.state.focus(now, like),
            },
        }
        self.save_home();
    }

    /// `window timer`, which has seen that this can be read.
    pub(super) fn start_timer(&mut self, typed: &str) {
        self.look_home();
        if let Some((length, name)) = time::read(typed) {
            let started = self.at_home.state.start(length, &name, clock::unix_ms());
            if started.is_none() {
                self.files
                    .log("a timer wasn't started, as there are too many");
            }
            self.save_home();
        }
    }

    /// The middle button on the pill.
    pub(super) fn click_pill(&mut self) {
        self.look_home();
        let home = &mut self.at_home;
        let now = now();
        if let Some(pill) = home.state.pill(now.at, home.turned) {
            desk::toggle(&mut home.state, pill.key, now, &self.settings.home);
            // Paused, it would make room for the next one that runs.
            home.turned = Some(pill.key);
            self.save_home();
        }
    }

    pub(super) fn turn_pill(&mut self, by: i32) {
        let home = &mut self.at_home;
        let to = home.state.turn(clock::unix_ms(), home.turned, by);
        home.turned = to.or(home.turned);
    }

    /// The calendar with the list, and beside them the rest, or under it on a narrow monitor.
    pub(super) fn home_sheet(&self, monitor: &str) -> (Sheet, Pictures) {
        let calendar = self.calendar_sheet();
        let strip = self
            .strips
            .iter()
            .find(|strip| strip.screen.name == monitor);
        let most = strip.map_or(f32::MAX, |strip| {
            let work = strip.screen.work;
            (work.right - work.left) as f32 / strip.screen.scale - 40.0
        });
        let rem = self.settings.theme.font_size;
        let (list, rest) = self.with_shown(|shown| (shown.list_sheet(), shown.sheet()));
        // Under the calendar, which leaves room there beside the rest.
        let left = match list {
            Some(list) => lay::together(calendar, list, rem, 0.0),
            None => calendar,
        };
        let sheet = match rest {
            Some(rest) => lay::together(left, rest, rem, most),
            None => left,
        };
        (sheet, self.covers.clone())
    }

    fn with_shown<T>(&self, run: impl FnOnce(Shown) -> T) -> T {
        let playing = self.state.playing.as_ref();
        run(Shown {
            state: &self.at_home.state,
            desk: &self.at_home.desk,
            like: &self.settings.home,
            now: now(),
            rem: self.settings.theme.font_size,
            player: playing.map(|playing| (&self.players, playing.app_id.as_str())),
            capture: self.capture_users(),
        })
    }

    /// The panel has just opened.
    pub(super) fn home_opened(&mut self, keyed: bool) {
        self.at_home.keyed = keyed;
        self.at_home.gave_back = false;
        self.see_home();
        if quiet() {
            return;
        }
        let send = (self.send)();
        self.at_home.outside = Outside::start(move |at| send(Event::Outside(at)));
    }

    fn see_home(&mut self) {
        if self.at_home.state.is_lit() {
            self.at_home.state.see();
            self.save_home();
            if self.at_home.said.is_some() {
                (self.tip, self.announcing) = (None, false);
            }
        }
    }

    /// It closes, whoever closed it.
    pub(super) fn home_closed(&mut self) {
        self.at_home.outside = None;
        let home = &mut self.at_home;
        let changed = home.desk.leave(&mut home.state);
        if home.state.tidy() | changed {
            self.save_home();
        }
    }

    /// A button went down somewhere on the screen.
    pub(super) fn home_outside(&mut self, at: POINT) -> Result<()> {
        let Some(open) = self.open_flyout().filter(|open| open.kind == Kind::Home) else {
            return Ok(());
        };
        // With the focus it's told in another way. The bar's own clicks close it or don't.
        let on_bar = self.strips.iter().any(|strip| {
            let mut areas = strip.areas().into_iter();
            strip.clickable
                && areas.any(|area| {
                    (area.left..area.right).contains(&at.x)
                        && (area.top..area.bottom).contains(&at.y)
                })
        });
        if open.before.is_some() || on_bar || open.has(at.x, at.y) {
            return Ok(());
        }
        self.close_flyout(false)
    }

    /// The panel has the focus only while someone types there, unless a key opened it.
    fn hold_the_focus(&mut self) {
        let typing = self.at_home.desk.is_typing();
        let keyed = self.at_home.keyed;
        let open = self.flyouts.last_mut().filter(|open| open.is_open());
        let Some(open) = open.filter(|open| open.kind == Kind::Home) else {
            return;
        };
        if typing && let Some((at, high)) = open.caret() {
            typing::compose_at(open.window, at, high);
        }
        if quiet() || keyed {
            return;
        }
        if typing && open.before.is_none() {
            let front = unsafe { GetForegroundWindow() };
            open.before = Waiting::send(front, open.window);
            self.at_home.gave_back = false;
            if open.before.is_none() {
                self.files
                    .log("the panel couldn't take the focus to type in it");
            }
        } else if !typing && let Some(before) = open.before.take() {
            let ours = open.window;
            let had = unsafe { GetForegroundWindow() } == ours;
            if let Some(gone) = before.end(ours) {
                self.impatient = Some(gone);
            }
            self.at_home.gave_back = had && unsafe { GetForegroundWindow() } != ours;
        }
    }

    pub(super) fn act_home(&mut self, does: Do) {
        self.look_home();
        let home = &mut self.at_home;
        let done = home
            .desk
            .act(does, &mut home.state, now(), &self.settings.home);
        self.home_done(done);
        // The keyboard stays with what's typed.
        match does {
            Do::Type(which) => self.go_to_field(which),
            // The editor has to be there first.
            Do::NewEvent(_) | Do::OpenEvent(_) => {
                self.try_flyout(Self::show_flyout);
                let title = matches!(does, Do::NewEvent(_));
                self.go_to_field(Which::EventTitle);
                if !title {
                    self.at_home.desk.finish(&mut self.at_home.state);
                }
            }
            _ => {}
        }
    }

    fn go_to_field(&mut self, which: Which) {
        let id = match which {
            Which::Time => "timer time".into(),
            Which::Name => "timer name".into(),
            Which::Add => "list add".into(),
            Which::Todo(id) => row_of(id),
            Which::EventTitle => "event title".into(),
            Which::EventTime => "event time".into(),
        };
        self.try_flyout(|app| {
            let open = app.flyouts.last_mut().filter(|open| open.is_open());
            open.map_or(Ok(()), |open| open.go_to(&id))
        });
    }

    fn begin_typing(&mut self, which: Which) {
        let typing = self.at_home.desk.typing.as_ref();
        if typing.is_none_or(|(of, _)| *of != which) {
            self.act_home(Do::Type(which));
        }
    }

    /// What happened on the panel that only it knows what to do with. None if it's for the flyout.
    pub(super) fn home_input(&mut self, input: &Input) -> Option<Result<()>> {
        let open = self.open_flyout().filter(|open| open.kind == Kind::Home)?;
        let which = open
            .focused()
            .and_then(|part| match (&part.role, &part.act) {
                (Role::Edit(_), Some(Act::Home(Do::Type(which)))) => Some(*which),
                _ => None,
            });
        let row = open.focused().and_then(|part| todo_of(&part.id));
        let on_time = open.hovered() == Some("timer time");
        let window = open.window;
        let typing = self.at_home.desk.typing.as_ref().map(|(which, _)| *which);
        let combo = |key: u16, shift| Combo {
            ctrl: held(VK_CONTROL),
            alt: held(VK_MENU),
            shift,
            win: false,
            key,
        };
        // Someone's there.
        if !matches!(input, Input::Leave | Input::Away | Input::Lost) {
            self.see_home();
        }
        let home = &mut self.at_home;
        match input {
            Input::Away if std::mem::take(&mut home.gave_back) => {}
            Input::Letter(' ') if std::mem::take(&mut home.skips_space) => {}
            Input::Letter(letter) => {
                if typing.is_none() {
                    self.begin_typing(which?);
                }
                self.at_home.desk.insert(letter.encode_utf8(&mut [0; 4]));
            }
            Input::Key(key, shift) if typing.is_some() => {
                let up = [(VK_UP, true), (VK_DOWN, false)];
                let step = up.into_iter().find(|(way, _)| way.0 == *key);
                match (step, field::key(combo(*key, *shift))) {
                    (Some((_, up)), _) if typing == Some(Which::Time) => {
                        home.desk.step(up, &home.state);
                    }
                    (_, Some(field::Key::Tab)) => {
                        let done = home.desk.key(field::Key::Tab, &mut home.state, now());
                        self.home_done(done);
                        return Some(self.tab_on(*key, *shift));
                    }
                    (_, Some(does)) => self.type_key(window, does),
                    // It types something, or nothing.
                    (_, None) => return Some(Ok(())),
                }
            }
            Input::Nudge(way) if typing.is_some() => {
                let key = match way {
                    Nudge::Back => VK_LEFT,
                    Nudge::On => VK_RIGHT,
                    Nudge::Pin | Nudge::Unpin => return Some(Ok(())),
                };
                let combo = Combo {
                    ctrl: true,
                    ..combo(key.0, held(VK_SHIFT))
                };
                if let Some(does) = field::key(combo) {
                    self.type_key(window, does);
                }
            }
            Input::Key(key, _) if VIRTUAL_KEY(*key) == VK_DELETE => self.act_home(Do::Delete(row?)),
            Input::Key(key, _) if VIRTUAL_KEY(*key) == VK_Z && held(VK_CONTROL) => {
                self.act_home(Do::Undo);
            }
            Input::Key(key, _) => {
                home.skips_space = VIRTUAL_KEY(*key) == VK_SPACE;
                return None;
            }
            Input::Wheel(delta) if on_time => {
                self.wheel += delta;
                let steps = self.wheel / WHEEL_DELTA as i32;
                self.wheel %= WHEEL_DELTA as i32;
                for _ in 0..steps.unsigned_abs().min(20) {
                    home.desk.step(steps > 0, &home.state);
                }
            }
            Input::Wish(id, crate::access::Wish::Write(text)) => {
                let part = self.open_flyout()?.sheet().find(id)?;
                let Some(Act::Home(Do::Type(which))) = part.act else {
                    return Some(Ok(()));
                };
                self.begin_typing(which);
                let home = &mut self.at_home;
                if let Some((_, field)) = &mut home.desk.typing {
                    field.select_all();
                    if text.is_empty() {
                        field.remove();
                    }
                }
                home.desk.insert(text);
            }
            _ => return None,
        }
        Some(self.home_shows())
    }

    /// Puts what's different on the panel, and the focus where it belongs.
    fn home_shows(&mut self) -> Result<()> {
        self.go_on_home();
        self.show_flyout()?;
        self.hold_the_focus();
        Ok(())
    }

    fn type_key(&mut self, window: HWND, does: field::Key) {
        let home = &mut self.at_home;
        let done = home.desk.key(does, &mut home.state, now());
        if done.pastes
            && let Some(text) = clipboard::text(window)
        {
            home.desk.insert(&text);
        }
        if done.copies
            && let Some((_, field)) = &mut home.desk.typing
            && clipboard::put(window, field.selected())
            && does == field::Key::Cut
        {
            field.remove();
        }
        self.home_done(done);
    }

    /// From one line to the next, which is typed in at once if it's one too.
    fn tab_on(&mut self, key: u16, shift: bool) -> Result<()> {
        self.show_flyout()?;
        let Some(open) = self.flyouts.last_mut().filter(|open| open.is_open()) else {
            return Ok(());
        };
        open.input(Input::Key(key, shift))?;
        let next = open
            .focused()
            .and_then(|part| match (&part.role, &part.act) {
                (Role::Edit(_), Some(Act::Home(Do::Type(which)))) => Some(*which),
                _ => None,
            });
        if let Some(which) = next {
            self.begin_typing(which);
        }
        self.home_shows()
    }

    /// What the flyout asks for that's about a line that's typed in or one of the list. `down` is whether a button went down.
    pub(super) fn home_asked(&mut self, ask: &Option<Ask>, down: bool) -> Result<bool> {
        match ask {
            Some(Ask::Place(Act::Home(Do::Type(which)), letter, extends)) => {
                let home = &self.at_home;
                let there = home.desk.typing.as_ref().is_some_and(|(of, _)| of == which);
                self.begin_typing(*which);
                // The time is there to be replaced, so the first click selects it.
                if (there || *which != Which::Time)
                    && let Some((_, field)) = &mut self.at_home.desk.typing
                {
                    field.place(*letter, *extends);
                }
            }
            Some(Ask::Word(Act::Home(Do::Type(which)), letter)) => {
                self.begin_typing(*which);
                if let Some((_, field)) = &mut self.at_home.desk.typing {
                    field.place(*letter, false);
                    field.select_word();
                }
            }
            Some(Ask::Nudge(key, way)) => {
                let down = match way {
                    Nudge::Pin => false,
                    Nudge::Unpin => true,
                    _ => return Ok(true),
                };
                if let Some(id) = todo_of(key)
                    && self.at_home.state.nudge(id, down)
                {
                    self.save_home();
                    self.show_flyout()?;
                    self.go_to_field(Which::Todo(id));
                }
            }
            Some(Ask::Carry(key, (_, y))) => {
                let Some(id) = todo_of(key) else {
                    return Ok(true);
                };
                let home = &mut self.at_home;
                if home.desk.finish(&mut home.state) {
                    self.save_home();
                }
                let open = self.open_flyout();
                let to =
                    open.map(|open| self.with_shown(|shown| shown.place_at(open.sheet(), id, *y)));
                let held = to.map(|to| (id, to));
                if held == self.at_home.desk.held {
                    return Ok(true);
                }
                self.at_home.desk.held = held;
                self.show_flyout()?;
                return Ok(true);
            }
            Some(Ask::Drop | Ask::Back) => {
                let home = &mut self.at_home;
                let stays = matches!(ask, Some(Ask::Drop));
                if home.desk.drop_held(stays, &mut home.state) {
                    self.save_home();
                }
            }
            // A click beside everything is done with typing.
            None if down && self.at_home.desk.is_typing() => {
                let on = self.open_flyout().and_then(|open| open.hovered());
                if on.is_none() {
                    let home = &mut self.at_home;
                    if home.desk.finish(&mut home.state) {
                        self.save_home();
                    }
                }
            }
            _ => return Ok(false),
        }
        self.home_shows()?;
        Ok(true)
    }

    /// After something on it was used.
    pub(super) fn home_used(&mut self) -> Result<()> {
        if self.is_home_open() {
            self.home_shows()?;
        }
        Ok(())
    }

    /// Only numbers, as the rest is its owner's.
    pub(super) fn report_home(&self) -> Value {
        let state = &self.at_home.state;
        let desk = &self.at_home.desk;
        let runs = |wanted: fn(&Run) -> bool| {
            state
                .timers
                .iter()
                .filter(|timer| wanted(&timer.run))
                .count()
        };
        json!({
            "timers": state.timers.len(),
            "running": runs(|run| matches!(run, Run::Ends(_))),
            "ended": runs(|run| matches!(run, Run::Ended(_))),
            "focus": state.focus.map(|focus| focus.phase),
            "open": state.open().count(),
            "events": state.events.len(),
            "editing": desk.draft.is_some(),
            "done": state.done().count(),
            "lit": state.is_lit(),
            "typing": desk.is_typing(),
            "typed": desk.typing.as_ref().map(|(_, field)| field.text.chars().count()),
            "caret": desk.typing.as_ref().map(|(_, field)| [field.caret, field.anchor]),
            "held": desk.held.map(|(_, to)| to),
            "owed": self.at_home.owed.len(),
            "sounded": self.at_home.sounded.iter().map(|chime| format!("{chime:?}")).collect::<Vec<_>>(),
        })
    }

    /// Leaves out of the status what's in the calendars, which tests only have made up ones of.
    fn without_events(status: &mut Value) {
        let parts = status["flyout"]["parts"].as_array_mut();
        for part in parts.into_iter().flatten() {
            if part["id"]
                .as_str()
                .is_some_and(|id| id.starts_with("event "))
            {
                (part["name"], part["text"]) = (Value::Null, Value::Null);
            }
        }
    }

    /// Leaves out of the status what's written on the panel, and what's said about it.
    pub(super) fn without_words(&self, status: &mut Value) {
        let on_pill = |strip: &super::Strip| strip.here.hover == Some(Hit::Item(Item::Clock));
        let runs = self.state.home.is_some();
        let said = self.at_home.said.as_ref();
        let ours = self
            .tip
            .as_ref()
            .is_some_and(|(_, tip)| Some(&tip.text) == said);
        // One about something of its owner's on the panel.
        let theirs = self.is_home_open()
            && self
                .open_flyout()
                .and_then(Flyout::tip)
                .is_some_and(|(id, ..)| is_own(id));
        if theirs || ours || runs && self.strips.iter().any(on_pill) {
            if let Some(tip) = status["tip"].as_str() {
                status["tip"] = json!(format!("{} letters", tip.chars().count()));
            }
        }
        if is_real() {
            Self::without_events(status);
        }
        if !self.is_home_open() {
            return;
        }
        let parts = status["flyout"]["parts"].as_array_mut();
        for part in parts.into_iter().flatten() {
            let id = part["id"].as_str().unwrap_or_default();
            if is_own(id) {
                (part["name"], part["text"]) = (Value::Null, Value::Null);
            }
        }
    }

    /// What a tip on the panel says, in lines that are short enough.
    pub(super) fn home_tip(&self, text: &str) -> String {
        if self.is_home_open() {
            wrap(text)
        } else {
            text.into()
        }
    }
}

/// Whether a part of the panel has something on it that only its owner should read.
fn is_own(id: &str) -> bool {
    let timer = id
        .strip_prefix("timer ")
        .and_then(|id| id.split(' ').next());
    id.starts_with("todo ")
        || id == "list deleted"
        || timer.is_some_and(|id| id.parse::<u64>().is_ok())
}

/// Has a running copy start one.
pub fn timer(typed: &str) -> std::result::Result<String, String> {
    let Some((length, _)) = time::read(typed) else {
        return Err("That isn't a time. Like: window timer 5m Tea, or 1:30, or 90s".into());
    };
    super::ask_with(super::ASK_TIMER, typed)?;
    Ok(format!("{} started", time::words(length)))
}
