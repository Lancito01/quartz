//! Reads the calendars someone chose, on a thread that only does while they're shown. What it says about trouble names no more
//! than the server or the file, as an address can be all it takes to read a calendar.

use crate::http::{Host, request_up_to};
use quartz_core::events::{Feed, MOST, Source};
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

#[cfg(test)]
mod tests {
    use super::*;
    use quartz_core::{calendar::Day, events::sources};
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };

    fn calendar(title: &str) -> String {
        format!(
            "BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:20261228T090000\nSUMMARY:{title}\nEND:VEVENT\nEND:VCALENDAR\n"
        )
    }

    #[test]
    fn files_and_servers_are_read_and_a_failure_keeps_what_there_was() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        // More than any other answer may be.
        let long = calendar(&"x".repeat(400_000));
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let (mut stream, mut asked) = (stream.unwrap(), [0; 2048]);
                let size = stream.read(&mut asked).unwrap();
                let asked = String::from_utf8_lossy(&asked[..size]);
                let (status, body) = match asked.starts_with("GET /secret.ics ") {
                    true => ("200 OK", long.as_str()),
                    false => ("404 Not Found", ""),
                };
                let length = body.len();
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
                );
                _ = stream.write_all((head + body).as_bytes());
            }
        });
        let path = std::env::temp_dir().join(format!("quartz-agenda-{}.ics", std::process::id()));
        std::fs::write(&path, calendar("From a file")).unwrap();
        let (tx, rx) = mpsc::channel();
        let agendas = Agendas::start(move |agenda| _ = tx.send(agenda));
        let next = || rx.recv_timeout(Duration::from_secs(20)).unwrap();
        let look = |given: &str| agendas.look(Some((sources(given).unwrap(), true)));
        let titles = |agenda: &Agenda| -> Vec<String> {
            let day = Day::new(2026, 12, 28);
            let all = agenda
                .feeds
                .iter()
                .flat_map(|feed| feed.between(day, day, &|at| at));
            all.map(|entry| entry.title.chars().take(11).collect())
                .collect()
        };
        let file = path.to_str().unwrap();
        look(&format!("{file}; http://localhost:{port}/secret.ics"));
        let both = next();
        assert_eq!(titles(&both), ["From a file", "xxxxxxxxxxx"]);
        assert_eq!(both.trouble, None);
        // Again at once from what it has, and later from what's in the file by then.
        look(file);
        assert_eq!(titles(&next()), ["From a file"]);
        std::fs::write(&path, calendar("Another one")).unwrap();
        assert_eq!(titles(&next()), ["Another one"]);
        std::fs::write(&path, "nothing").unwrap();
        let wrong = next();
        assert_eq!(titles(&wrong), ["Another one"]);
        let name = path.file_name().unwrap().to_str().unwrap();
        assert_eq!(
            wrong.trouble.unwrap(),
            format!("{name}: it isn't a calendar")
        );
        // Its path isn't told.
        look(&format!("http://localhost:{port}/other.ics"));
        let trouble = next().trouble.unwrap();
        assert_eq!(trouble, "localhost: it answers 404");
        agendas.look(None);
        assert!(rx.recv_timeout(Duration::from_millis(300)).is_err());
        std::fs::remove_file(path).unwrap();
    }
}
