use crate::{
    clock::ticks,
    image::{self, Picture},
};
use quartz_core::{
    music::is_music,
    players::{Choice, Timeline, after, shown},
};
use std::{
    sync::{
        Arc,
        mpsc::{self, Sender},
    },
    time::Duration,
};
use windows::{
    Foundation::TypedEventHandler,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx},
};
use windows_core::Result;

/// The side the cover is kept in, enough for the bar at 100% to 150% scaling.
const COVER: u32 = 320;
const COVER_BYTES_MAX: u64 = 16 << 20;

/// What a player is playing.
#[derive(Clone, Debug, PartialEq)]
pub struct Playing {
    pub app_id: String,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub music: bool,
    pub cover: Option<Arc<Picture>>,
    /// None for what has no end, and for players that don't say.
    pub timeline: Option<Timeline>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Toggle,
    Previous,
    Next,
}

enum Ask {
    /// Another session is in front, or some came or went.
    Session,
    News(News),
    Do(Command),
    /// This player, until Windows moves on.
    Pick(String),
    /// To the next player, or the one before.
    Step(i32),
}

/// What changed about a session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum News {
    Playback,
    Track,
    Time,
}

#[derive(Clone)]
pub struct Media(Sender<Ask>);

impl Media {
    /// Calls `report` when what's playing changes, with `None` when nothing has anything to play.
    pub fn start(
        report: impl Fn(Option<Playing>) + Send + 'static,
        log: impl Fn(String) + Send + 'static,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let asks = tx.clone();
        std::thread::Builder::new()
            .name("media".into())
            .spawn(move || {
                unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
                let manager = match connect(&asks) {
                    Ok(manager) => manager,
                    Err(error) => {
                        return log(format!(
                            "media: Windows' media sessions aren't available: {error}"
                        ));
                    }
                };
                let mut watched: Option<Watched> = None;
                let mut choice = None;
                let mut last = None;
                _ = asks.send(Ask::Session);
                while let Ok(ask) = rx.recv() {
                    // A new track comes as a burst of events, and the title before its cover.
                    let mut asks_now = vec![ask];
                    if !matches!(asks_now[0], Ask::Do(_) | Ask::Step(_) | Ask::Pick(_)) {
                        std::thread::sleep(Duration::from_millis(30));
                    }
                    asks_now.extend(rx.try_iter());
                    let mut track = false;
                    let mut playback = false;
                    for ask in asks_now {
                        match ask {
                            Ask::Session | Ask::Step(_) | Ask::Pick(_) => {
                                let players = Players::now(&manager);
                                choice = match ask {
                                    Ask::Step(by) => players.step(choice.as_ref(), by).or(choice),
                                    Ask::Pick(id) => Some(Choice {
                                        id,
                                        over: players.current.clone(),
                                    }),
                                    _ => choice,
                                };
                                let current = players.shown(choice.as_ref());
                                if watched.as_ref().map(|w| &w.session) != current {
                                    let tell = |news| {
                                        let asks = asks.clone();
                                        move || _ = asks.send(Ask::News(news))
                                    };
                                    watched =
                                        current.and_then(|s| Watched::new(s.clone(), tell).ok());
                                    track = true;
                                }
                            }
                            Ask::News(News::Track) => track = true,
                            Ask::News(_) => playback = true,
                            Ask::Do(command) => {
                                if let Some(watched) = &watched
                                    && let Err(error) = watched.run(command)
                                {
                                    log(format!("media: {command:?} failed: {error}"));
                                }
                            }
                        }
                    }
                    if !track && !playback {
                        continue;
                    }
                    let now = match (&mut watched, &last) {
                        (Some(watched), Some(last)) if !track => watched.playback(last),
                        (Some(watched), _) => watched.read(last.as_ref()),
                        (None, _) => Ok(None),
                    }
                    .unwrap_or_else(|error| {
                        log(format!("media: {error}"));
                        None
                    });
                    if now != last {
                        last.clone_from(&now);
                        report(now);
                    }
                }
            })
            .expect("a thread can be started");
        Self(tx)
    }

    pub fn send(&self, command: Command) {
        _ = self.0.send(Ask::Do(command));
    }

    /// Shows the player of this id, until Windows moves on to another itself.
    pub fn pick(&self, id: &str) {
        _ = self.0.send(Ask::Pick(id.into()));
    }

    /// Shows another player, until Windows moves on to one itself.
    pub fn step(&self, by: i32) {
        _ = self.0.send(Ask::Step(by));
    }
}

fn connect(asks: &Sender<Ask>) -> Result<Manager> {
    let manager = Manager::RequestAsync()?.join()?;
    let tx = asks.clone();
    manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        _ = tx.send(Ask::Session);
        Ok(())
    }))?;
    let tx = asks.clone();
    manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
        _ = tx.send(Ask::Session);
        Ok(())
    }))?;
    Ok(manager)
}

/// The sessions there are, and which one Windows has in front.
struct Players {
    sessions: Vec<Session>,
    ids: Vec<String>,
    current: Option<String>,
}

impl Players {
    fn now(manager: &Manager) -> Self {
        let id = |session: &Session| Some(session.SourceAppUserModelId().ok()?.to_string());
        let sessions = manager.GetSessions().map(|all| all.into_iter().collect());
        let mut sessions: Vec<Session> = sessions.unwrap_or_default();
        sessions.retain(|session| id(session).is_some());
        Self {
            ids: sessions.iter().filter_map(id).collect(),
            sessions,
            current: manager.GetCurrentSession().ok().as_ref().and_then(id),
        }
    }

    fn shown(&self, choice: Option<&Choice>) -> Option<&Session> {
        let index = shown(&self.ids, self.current.as_deref(), choice)?;
        self.sessions.get(index)
    }

    /// The next one that has something to play.
    fn step(&self, choice: Option<&Choice>, by: i32) -> Option<Choice> {
        let from = shown(&self.ids, self.current.as_deref(), choice)?;
        let plays = |index: &usize| {
            let title = |session: &Session| -> Result<_> {
                session.TryGetMediaPropertiesAsync()?.join()?.Title()
            };
            title(&self.sessions[*index]).is_ok_and(|title| !title.is_empty())
        };
        let next = after(self.sessions.len(), from, by).find(plays)?;
        Some(Choice {
            id: self.ids[next].clone(),
            over: self.current.clone(),
        })
    }
}

pub(crate) struct Watched {
    pub session: Session,
    tokens: (i64, i64, i64),
    /// What the player last said about its time: where it is, its start and end, and when that was.
    said: Option<[i64; 4]>,
}

impl Watched {
    /// `tell` gives what to call for each kind of news.
    pub fn new<F: Fn() + Send + 'static>(
        session: Session,
        tell: impl Fn(News) -> F,
    ) -> Result<Self> {
        let on = tell(News::Playback);
        let playback = session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
            on();
            Ok(())
        }))?;
        let on = tell(News::Track);
        let track = session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
            on();
            Ok(())
        }))?;
        let on = tell(News::Time);
        let time = session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
            on();
            Ok(())
        }))?;
        Ok(Self {
            session,
            tokens: (playback, track, time),
            said: None,
        })
    }

    fn is_playing(&self) -> Result<bool> {
        Ok(self.session.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing)
    }

    /// Goes to this many seconds from the start.
    pub fn seek(&self, to: f64) -> Result<()> {
        let start = self.said.map_or(0, |[_, start, ..]| start);
        let to = start + (to * 1e7) as i64;
        self.session.TryChangePlaybackPositionAsync(to)?;
        Ok(())
    }

    /// Whether what the player says about its time is news, and that.
    fn timeline(&mut self) -> (bool, Option<Timeline>) {
        let ask = || -> Result<[i64; 4]> {
            let time = self.session.GetTimelineProperties()?;
            Ok([
                time.Position()?.Duration,
                time.StartTime()?.Duration,
                time.EndTime()?.Duration,
                time.LastUpdatedTime()?.UniversalTime,
            ])
        };
        let said = ask().ok();
        let new = said != self.said;
        self.said = said;
        let line = said
            .and_then(|[position, start, end, at]| Timeline::of(position, start, end, at, ticks()));
        (new, line)
    }

    /// The same track, playing or not, and how far it is.
    pub fn playback(&mut self, last: &Playing) -> Result<Option<Playing>> {
        let playing = self.is_playing()?;
        let timeline = match self.timeline() {
            (true, line) => line,
            // Many don't say anything when they stop or go on.
            (false, _) if playing != last.playing => {
                last.timeline.map(|line| line.held(ticks(), last.playing))
            }
            (false, _) => last.timeline,
        };
        Ok(Some(Playing {
            playing,
            timeline,
            ..last.clone()
        }))
    }

    pub fn read(&mut self, last: Option<&Playing>) -> Result<Option<Playing>> {
        let properties = self.session.TryGetMediaPropertiesAsync()?.join()?;
        let title = properties.Title()?.to_string();
        if title.is_empty() {
            return Ok(None);
        }
        let app_id = self.session.SourceAppUserModelId()?.to_string();
        let artist = properties.Artist()?.to_string();
        // A track without a cover, or with one that can't be read, only goes without.
        let mut cover = properties
            .Thumbnail()
            .and_then(|thumbnail| image::from_stream(&thumbnail, COVER_BYTES_MAX, COVER, COVER))
            .ok()
            .map(Arc::new);
        if let Some(before) = last.and_then(|last| last.cover.as_ref())
            && cover.as_ref() == Some(before)
        {
            cover = Some(before.clone());
        }
        let music = is_music(
            &app_id,
            &artist,
            &properties.AlbumTitle()?.to_string(),
            cover.as_ref().map(|c| c.original),
        );
        Ok(Some(Playing {
            playing: self.is_playing()?,
            app_id,
            title,
            artist,
            music,
            cover,
            timeline: self.timeline().1,
        }))
    }

    pub fn run(&self, command: Command) -> Result<()> {
        match command {
            Command::Toggle => self.session.TryTogglePlayPauseAsync()?,
            Command::Previous => self.session.TrySkipPreviousAsync()?,
            Command::Next => self.session.TrySkipNextAsync()?,
        };
        Ok(())
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        _ = self.session.RemovePlaybackInfoChanged(self.tokens.0);
        _ = self.session.RemoveMediaPropertiesChanged(self.tokens.1);
        _ = self.session.RemoveTimelinePropertiesChanged(self.tokens.2);
    }
}
