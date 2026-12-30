//! Reads the calendars someone chose, on a thread that only does while they're shown. What it says about trouble names no more
//! than the server or the file, as an address can be all it takes to read a calendar.

use super::events::{Feed, MOST};
use quartz_widget::{
    given::Source,
    private::http::{Host, request_up_to},
};
use std::{
    path::Path,
    sync::{
        Arc,
        mpsc::{self, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant, SystemTime},
};

/// How long an answer of a server is good for, and how soon to ask again without one.
const OLD: Duration = Duration::from_secs(30 * 60);
const AGAIN: Duration = Duration::from_secs(60);
/// How often files are looked at, with their events in view and without.
const LOOK: Duration = Duration::from_secs(2);
const GLANCE: Duration = Duration::from_secs(60);

/// What's known by now.
#[derive(Clone, Default)]
pub struct Agenda {
    pub feeds: Vec<Arc<Feed>>,
    pub trouble: Option<String>,
}

type Wanted = Option<(Vec<Source>, bool)>;

pub struct Agendas(Sender<Wanted>);

struct One {
    source: Source,
    feed: Option<Arc<Feed>>,
    trouble: Option<String>,
    /// When there's something to do again.
    next: Instant,
    /// Of a file, to see that it's another.
    stamp: Option<(SystemTime, u64)>,
}

impl One {
    fn new(source: &Source) -> Self {
        Self {
            source: source.clone(),
            feed: None,
            trouble: None,
            next: Instant::now(),
            stamp: None,
        }
    }

    /// Whether anything is different now.
    fn read(&mut self, near: bool) -> bool {
        let (name, text) = match &self.source {
            Source::File(path) => {
                self.next = Instant::now() + if near { LOOK } else { GLANCE };
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let about = std::fs::metadata(path).ok();
                let stamp = about.and_then(|about| Some((about.modified().ok()?, about.len())));
                if stamp.is_some() && stamp == self.stamp {
                    return false;
                }
                self.stamp = stamp;
                (name.into_owned(), file(path, stamp.map(|(_, size)| size)))
            }
            Source::Address(address) => {
                let host = Host {
                    name: address.host.clone(),
                    port: address.port,
                    secure: address.secure,
                    strict: true,
                };
                let text = match request_up_to(&host, &address.path, MOST) {
                    Ok((200, text)) => Ok(text),
                    Ok((status, _)) => Err(format!("it answers {status}")),
                    Err(_) => Err("it can't be reached".into()),
                };
                self.next = Instant::now() + if text.is_ok() { OLD } else { AGAIN };
                (address.host.clone(), text)
            }
        };
        match text.and_then(|text| Feed::read(&text)) {
            Ok(feed) => {
                (self.feed, self.trouble) = (Some(Arc::new(feed)), None);
                true
            }
            // What was there is still better than nothing.
            Err(why) => {
                let trouble = Some(format!("{name}: {why}"));
                let other = trouble != self.trouble;
                self.trouble = trouble;
                other
            }
        }
    }
}

fn file(path: &Path, size: Option<u64>) -> Result<String, String> {
    match size {
        None => Err("there's no such file".into()),
        Some(size) if size > MOST as u64 => Err("it's too large".into()),
        Some(_) => {
            let bytes = std::fs::read(path).map_err(|_| "it can't be read")?;
            Ok(String::from_utf8_lossy(&bytes).into_owned())
        }
    }
}

impl Agendas {
    /// Reads nothing before it's told what.
    pub fn start(report: impl Fn(Agenda) + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel::<Wanted>();
        std::thread::spawn(move || {
            let (mut all, mut shown, mut near) = (Vec::<One>::new(), false, false);
            loop {
                let now = Instant::now();
                let next = all.iter().map(|one| one.next).min();
                let message = match next.filter(|_| shown) {
                    Some(next) => rx.recv_timeout(next.saturating_duration_since(now)),
                    None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                };
                let mut say = false;
                match message {
                    Err(RecvTimeoutError::Disconnected) => return,
                    Err(RecvTimeoutError::Timeout) => {}
                    Ok(None) => shown = false,
                    Ok(Some((sources, closer))) => {
                        near = closer;
                        let mut old = std::mem::take(&mut all);
                        for source in &sources {
                            let at = old.iter().position(|one| one.source == *source);
                            all.push(at.map_or_else(|| One::new(source), |at| old.swap_remove(at)));
                        }
                        // At once, instead of when it would have been its turn.
                        let files = all.iter_mut().filter(|one| near && one.stamp.is_some());
                        files.for_each(|one| one.next = Instant::now());
                        // What it has already, as whoever asks may have forgotten.
                        (shown, say) = (true, all.iter().all(|one| one.feed.is_some()));
                    }
                }
                if !shown {
                    continue;
                }
                if say {
                    report(agenda(&all));
                }
                let now = Instant::now();
                let mut changed = false;
                for one in all.iter_mut().filter(|one| one.next <= now) {
                    changed |= one.read(near);
                }
                if changed {
                    report(agenda(&all));
                }
            }
        });
        Self(tx)
    }

    /// Reads these from now on, and files more often if they're in view, or rests.
    pub fn look(&self, sources: Option<(Vec<Source>, bool)>) {
        _ = self.0.send(sources);
    }
}

fn agenda(all: &[One]) -> Agenda {
    Agenda {
        feeds: all.iter().filter_map(|one| one.feed.clone()).collect(),
        trouble: all.iter().find_map(|one| one.trouble.clone()),
    }
}

