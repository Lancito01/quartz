//! What's on in the calendars someone chose, for the clock's panel and what's
//! beside the clock. They're only read while one of them shows them.

use super::{App, Event};
use quartz_core::{
    calendar::{self, Day},
    events::{Entry, Source, sources},
    home::own,
    settings::Item,
};
use quartz_platform::{
    agenda::{Agenda, Agendas},
    clock,
};
use std::{cell::RefCell, rc::Rc};

type Made = ([Day; 2], Rc<Vec<Entry>>);

#[derive(Default)]
pub struct Diary {
    /// Only there once it was wanted.
    source: Option<Agendas>,
    /// Whether the panel is there.
    open: bool,
    /// The setting it reads by, and whether what's read is in view.
    looked: Option<(String, bool)>,
    known: Option<Agenda>,
    /// The days worked out last, and what's on in them.
    made: RefCell<Vec<Made>>,
}

impl Diary {
    fn sources(&self) -> Option<(Vec<Source>, bool)> {
        let (given, near) = self.looked.as_ref()?;
        Some((sources(given).ok()?, *near))
    }
}

impl App {
    /// The panel of the clock is there now, or not.
    pub(super) fn open_calendars(&mut self, open: bool) {
        self.diary.open = open;
        self.look_at_calendars();
    }

    /// Has them read only while something shows them.
    pub(super) fn look_at_calendars(&mut self) {
        let given = self.settings.clock.calendars.trim();
        let near = self.diary.open;
        let home = self.settings.home.events && self.on_a_bar(Item::Clock);
        let shown = !given.is_empty() && (near || home);
        let wanted = shown.then(|| (given.to_owned(), near));
        let diary = &mut self.diary;
        if wanted == diary.looked {
            return;
        }
        let of = |looked: &Option<(String, bool)>| looked.as_ref().map(|(given, _)| given.clone());
        if of(&wanted) != of(&diary.looked) {
            (diary.known, diary.made) = (None, RefCell::default());
        }
        diary.looked = wanted;
        let sources = diary.sources();
        if diary.source.is_none() && sources.is_none() {
            return;
        }
        let source = diary.source.get_or_insert_with(|| {
            let send = (self.send)();
            Agendas::start(move |agenda| send(Event::Agenda(agenda)))
        });
        source.look(sources);
    }

    /// The PC slept, and time went on without the thread.
    pub(super) fn calendars_woke(&self) {
        if let (Some(source), Some(sources)) = (&self.diary.source, self.diary.sources()) {
            source.look(Some(sources));
        }
    }

    pub(super) fn take_agenda(&mut self, agenda: Agenda) {
        // One that was on its way when nothing showed it any more.
        if self.diary.looked.is_some() {
            (self.diary.known, self.diary.made) = (Some(agenda), RefCell::default());
        }
    }

    /// What's on in these days: one's own events, and those of the calendars chosen. None if there's neither.
    pub(super) fn events(&self, days: [Day; 2]) -> Option<Rc<Vec<Entry>>> {
        let mine = own::between(self.own_events(), days);
        let read = self.read_events(days);
        if mine.is_empty() {
            return read;
        }
        let mut all = mine;
        all.extend(read.iter().flat_map(|read| read.iter().cloned()));
        sort(&mut all);
        Some(Rc::new(all))
    }

    /// Those of the calendars chosen, which are only worked out once. None if none is.
    fn read_events(&self, days: [Day; 2]) -> Option<Rc<Vec<Entry>>> {
        self.diary.looked.as_ref()?;
        let mut made = self.diary.made.borrow_mut();
        if let Some((_, all)) = made.iter().find(|(of, _)| *of == days) {
            return Some(all.clone());
        }
        let feeds = self.diary.known.iter().flat_map(|known| &known.feeds);
        let all = feeds.flat_map(|feed| feed.between(days[0], days[1], &clock::here));
        let mut all: Vec<Entry> = all.collect();
        sort(&mut all);
        // The same calendar can be there twice.
        all.dedup();
        let all = Rc::new(all);
        // That of the calendar and that of the home section.
        if made.len() > 1 {
            made.remove(0);
        }
        made.push((days, all.clone()));
        Some(all)
    }

    /// What the home section goes by: today's and tomorrow's, and what the clock here shows.
    pub(super) fn events_at_home(&self) -> Option<(Rc<Vec<Entry>>, i64)> {
        if !self.settings.home.events {
            return None;
        }
        let now = clock::here(clock::unix_ms().div_euclid(1000));
        let today = Day::from_number(now.div_euclid(86_400));
        Some((self.events([today, today.plus(1)])?, now))
    }

    pub(super) fn agenda<'a>(&'a self, entries: &'a [Entry]) -> calendar::Agenda<'a> {
        let known = self.diary.known.as_ref();
        calendar::Agenda {
            entries,
            // Without any calendar to read, there's nothing to wait for.
            known: known.is_some() || self.diary.looked.is_none(),
            trouble: known.and_then(|known| known.trouble.as_deref()),
            own: Some(self.own_editor()),
        }
    }
}

/// Whole days first.
fn sort(all: &mut [Entry]) {
    all.sort_by(|a, b| (!a.whole_day, a).cmp(&(!b.whole_day, b)));
}
