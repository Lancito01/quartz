//! Every player there is, for as long as someone looks at them. `media` only follows the one on the bar.

use crate::media::{Command, News, Playing, Watched};
use std::{
    sync::mpsc::{self, Sender},
    time::Duration,
};
use windows::{
    Foundation::TypedEventHandler,
    Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager,
    Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx},
};
use windows_core::Result;

#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    /// The app's, with a number for each more of the same app.
    pub id: String,
    pub playing: Playing,
    pub album: String,
    /// What it lets others do.
    pub previous: bool,
    pub next: bool,
    pub seek: bool,
}

enum Ask {
    /// Some came or went.
    Listed,
    News(String, News),
    Do(String, Command),
    Seek(String, f64),
    Stop,
}

/// Ends with whoever looked at them.
pub struct Sessions(Sender<Ask>);

impl Drop for Sessions {
    fn drop(&mut self) {
        _ = self.0.send(Ask::Stop);
    }
}

struct One {
    id: String,
    watched: Watched,
    last: Option<Player>,
    /// None when nothing has changed, and whether the track may have.
    news: Option<bool>,
}

impl Sessions {
    /// Calls `report` with those that have something to play, now and whenever something changes.
    pub fn start(
        report: impl Fn(Vec<Player>) + Send + 'static,
        log: impl Fn(String) + Send + 'static,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let own = tx.clone();
        let run = move || -> Result<()> {
            unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
            let manager = Manager::RequestAsync().and_then(|asked| asked.join());
            let manager = manager.inspect_err(|error| {
                log(format!("players: {error}"));
                report(Vec::new());
            })?;
            let asks = own.clone();
            let listed = manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
                _ = asks.send(Ask::Listed);
                Ok(())
            }))?;
            let mut all = list(&manager, Vec::new(), &own);
            let mut last = None;
            loop {
                for one in &mut all {
                    if let Some(track) = one.news.take() {
                        one.last = read(one, track);
                    }
                }
                let now: Vec<_> = all.iter().filter_map(|one| one.last.clone()).collect();
                if last.as_ref() != Some(&now) {
                    last = Some(now.clone());
                    report(now);
                }
                let Ok(first) = rx.recv() else { break };
                if matches!(first, Ask::Listed | Ask::News(..)) {
                    // A new track comes as a burst of events.
                    std::thread::sleep(Duration::from_millis(30));
                }
                let mut stop = false;
                for ask in std::iter::once(first).chain(rx.try_iter()) {
                    let find = |id: &str| all.iter().find(|one| one.id == id);
                    let done = match ask {
                        Ask::Listed => {
                            all = list(&manager, all, &own);
                            Ok(())
                        }
                        Ask::News(id, news) => {
                            if let Some(one) = all.iter_mut().find(|one| one.id == id) {
                                one.news = Some(news == News::Track || one.news == Some(true));
                            }
                            Ok(())
                        }
                        Ask::Do(id, what) => find(&id).map_or(Ok(()), |one| one.watched.run(what)),
                        Ask::Seek(id, to) => find(&id).map_or(Ok(()), |one| one.watched.seek(to)),
                        Ask::Stop => {
                            stop = true;
                            Ok(())
                        }
                    };
                    if let Err(error) = done {
                        log(format!("players: {error}"));
                    }
                }
                if stop {
                    break;
                }
            }
            manager.RemoveSessionsChanged(listed)
        };
        _ = std::thread::Builder::new()
            .name("players".into())
            .spawn(move || _ = run());
        Self(tx)
    }

    pub fn send(&self, id: &str, command: Command) {
        _ = self.0.send(Ask::Do(id.into(), command));
    }

    /// Goes to this many seconds from the start.
    pub fn seek(&self, id: &str, to: f64) {
        _ = self.0.send(Ask::Seek(id.into(), to));
    }
}

/// Those there are now, going on with the ones that were there before.
fn list(manager: &Manager, mut before: Vec<One>, asks: &Sender<Ask>) -> Vec<One> {
    let sessions = manager.GetSessions().map(|all| all.into_iter().collect());
    let sessions: Vec<_> = sessions.unwrap_or_default();
    let mut all: Vec<One> = Vec::new();
    for session in sessions {
        let Ok(app) = session.SourceAppUserModelId() else {
            continue;
        };
        let app = app.to_string();
        let same = |one: &&One| one.id.split('#').next() == Some(&app);
        let id = match all.iter().filter(same).count() {
            0 => app.clone(),
            more => format!("{app}#{}", more + 1),
        };
        let known = |one: &One| one.id == id && one.watched.session == session;
        if let Some(at) = before.iter().position(known) {
            all.push(before.swap_remove(at));
            continue;
        }
        let tell = |news| {
            let (asks, id) = (asks.clone(), id.clone());
            move || _ = asks.send(Ask::News(id.clone(), news))
        };
        // One that's just going away is no loss.
        if let Ok(watched) = Watched::new(session, tell) {
            all.push(One {
                id,
                watched,
                last: None,
                news: Some(true),
            });
        }
    }
    all
}

/// None for one without a title, or that has gone.
fn read(one: &mut One, track: bool) -> Option<Player> {
    let last = one.last.as_ref();
    let playing = match last {
        Some(last) if !track => one.watched.playback(&last.playing),
        last => one.watched.read(last.map(|last| &last.playing)),
    };
    let playing = playing.ok()??;
    let session = &one.watched.session;
    let album = || session.TryGetMediaPropertiesAsync()?.join()?.AlbumTitle();
    let album = match last {
        Some(last) if !track => last.album.clone(),
        _ => album().unwrap_or_default().to_string(),
    };
    let lets = session.GetPlaybackInfo().and_then(|info| info.Controls());
    let can = |ask: fn(&_) -> Result<bool>| lets.as_ref().is_ok_and(|lets| ask(lets) == Ok(true));
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackControls as Lets;
    Some(Player {
        id: one.id.clone(),
        seek: can(Lets::IsPlaybackPositionEnabled) && playing.timeline.is_some(),
        previous: can(Lets::IsPreviousEnabled),
        next: can(Lets::IsNextEnabled),
        playing,
        album,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only looks at them, and says nothing of what's playing. A player of our own is in tests/players.rs.
    #[test]
    fn it_lists_the_players_and_ends_when_it_is_dropped() {
        let (tx, rx) = mpsc::channel();
        let sessions = Sessions::start(move |all| _ = tx.send(all), |error| panic!("{error}"));
        let all = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        for (index, one) in all.iter().enumerate() {
            assert!(!one.playing.title.is_empty());
            assert!(all[..index].iter().all(|other| other.id != one.id));
        }
        println!("{} players", all.len());
        sessions.send("nobody", Command::Toggle);
        sessions.seek("nobody", 5.0);
        drop(sessions);
        while rx.recv_timeout(Duration::from_secs(5)).is_ok() {}
        let ended = rx.recv_timeout(Duration::from_secs(5));
        assert_eq!(ended, Err(mpsc::RecvTimeoutError::Disconnected));
    }
}
