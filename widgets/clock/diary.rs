//! What's on in the calendars someone chose and in one's own, for the panel and what's beside the time. They're only read while
//! one of them shows them.

use super::{
    agenda::{Agenda, Agendas},
    events::Entry,
    home::{Own, own},
};
use quartz_widget::{
    Day, Host,
    given::{Source, sources},
    private::clock,
};
use std::{cell::RefCell, rc::Rc};

type Made = ([Day; 2], Rc<Vec<Entry>>);

#[derive(Default)]
pub struct Diary {
    /// Only there once it was wanted.
    source: Option<Agendas>,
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

    /// Has these read only while something shows them, which the panel does if they're `near`. Whether what's known is another.
    pub fn look(&mut self, given: &str, near: bool, on_bar: bool, host: &Host) -> bool {
        let given = given.trim();
        let shown = !given.is_empty() && (near || on_bar);
        let same = match &self.looked {
            Some((of, closer)) => shown && of == given && *closer == near,
            None => !shown,
        };
        if same {
            return false;
        }
        let wanted = shown.then(|| (given.to_owned(), near));
        let of = |looked: &Option<(String, bool)>| looked.as_ref().map(|(given, _)| given.clone());
        let other = of(&wanted) != of(&self.looked);
        if other {
            (self.known, self.made) = (None, RefCell::default());
        }
        self.looked = wanted;
        let sources = self.sources();
        if self.source.is_none() && sources.is_none() {
            return other;
        }
        let source = self.source.get_or_insert_with(|| {
            let host = host.clone();
            Agendas::start(move |agenda| host.post(agenda))
        });
        source.look(sources);
        other
    }

    /// The PC slept, and time went on without the thread.
    pub fn woke(&self) {
        if let (Some(source), Some(sources)) = (&self.source, self.sources()) {
            source.look(Some(sources));
        }
    }

    pub fn take(&mut self, agenda: Agenda) {
        // One that was on its way when nothing showed it any more.
        if self.looked.is_some() {
            (self.known, self.made) = (Some(agenda), RefCell::default());
        }
    }

    /// Whether the calendars were read by now. Without any to read, there's nothing to wait for.
    pub fn is_known(&self) -> bool {
        self.known.is_some() || self.looked.is_none()
    }

    pub fn trouble(&self) -> Option<&str> {
        self.known.as_ref()?.trouble.as_deref()
    }

    /// What's on in these days: one's own events, and those of the calendars chosen. None if there's neither.
    pub fn events(&self, own: &[Own], days: [Day; 2]) -> Option<Rc<Vec<Entry>>> {
        let mine = own::between(own, days);
        let read = self.read(days);
        if mine.is_empty() {
            return read;
        }
        let mut all = mine;
        all.extend(read.iter().flat_map(|read| read.iter().cloned()));
        sort(&mut all);
        Some(Rc::new(all))
    }

    /// Those of the calendars chosen, which are only worked out once. None if none is.
    fn read(&self, days: [Day; 2]) -> Option<Rc<Vec<Entry>>> {
        self.looked.as_ref()?;
        let mut made = self.made.borrow_mut();
        if let Some((_, all)) = made.iter().find(|(of, _)| *of == days) {
            return Some(all.clone());
        }
        let feeds = self.known.iter().flat_map(|known| &known.feeds);
        let all = feeds.flat_map(|feed| feed.between(days[0], days[1], &clock::here));
        let mut all: Vec<Entry> = all.collect();
        sort(&mut all);
        // The same calendar can be there twice.
        all.dedup();
        let all = Rc::new(all);
        // That of the calendar and that of the bar.
        if made.len() > 1 {
            made.remove(0);
        }
        made.push((days, all.clone()));
        Some(all)
    }
}

/// Whole days first.
fn sort(all: &mut [Entry]) {
    all.sort_by(|a, b| (!a.whole_day, a).cmp(&(!b.whole_day, b)));
}
