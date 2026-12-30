//! What's playing: a track on the bar, and a flyout that works every player there is.

pub mod sheet;
pub mod stand_in;

use quartz_widget::{
    Done, Face, Host, Input, News, Widget,
    flyout::Sheet,
    json::{self, Value, json},
    private::{
        clock,
        image::Picture,
        media::{Audio, Command, Media as Watch, Player, Playing, Sessions},
        program,
    },
    track::{Bars, Control, Cover, Style, Track},
};
use sheet::{AlbumArt, Players, Progress};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};

/// Its settings.
#[derive(Clone, Copy, Default)]
struct Like {
    style: Style,
    icon: bool,
    scroll: bool,
    art: AlbumArt,
    progress: Progress,
    bars: bool,
    follow: bool,
    cover: Cover,
    spin: bool,
    spin_all: bool,
}

pub struct Media {
    host: Host,
    like: Like,
    /// Whether anything may move.
    animated: bool,
    /// Players of a test instead of the real ones, which nothing is asked of or done to then.
    pub given: Option<Vec<Player>>,
    /// The one on the bar, and what its cover is known by.
    playing: Option<Playing>,
    cover: Option<String>,
    /// Hears of it from when it's first wanted, and does what the keys are for, also with nothing on the bar.
    watch: Option<Watch>,
    /// All of them, while the flyout or the card on the Home panel is there or about to be.
    pub players: Players,
    sessions: Option<Sessions>,
    /// Their covers, each with a name no other ever had, as whoever draws goes by that alone.
    covers: Vec<(String, Arc<Picture>)>,
    named: u32,
    /// Only runs once the bars have to follow the sound of an app, which is this one.
    audio: Option<Audio>,
    followed: Option<String>,
    heard: Arc<AtomicU64>,
    began: Instant,
}

/// What Windows says is playing.
pub struct Now(pub Option<Playing>);
/// And every player there is.
pub struct Listed(pub Vec<Player>);

pub fn make(host: Host) -> Media {
    let mut media = Media {
        host,
        like: Like::default(),
        animated: true,
        given: stand_in::players(),
        playing: None,
        cover: None,
        watch: None,
        players: Players::default(),
        sessions: None,
        covers: Vec::new(),
        named: 0,
        audio: None,
        followed: None,
        heard: Arc::default(),
        began: Instant::now(),
    };
    let first = media.given.iter().flatten().next().map(|one| one.playing.clone());
    media.play(first);
    media
}

impl Media {
    fn now(&self) -> f64 {
        self.began.elapsed().as_secs_f64()
    }

    /// What a cover is known by.
    fn name(&mut self, cover: &Arc<Picture>) -> String {
        if let Some((name, _)) = self.covers.iter().find(|one| Arc::ptr_eq(&one.1, cover)) {
            return name.clone();
        }
        self.named += 1;
        let name = format!("cover {}", self.named);
        self.covers.push((name.clone(), cover.clone()));
        name
    }

    /// Forgets the covers nothing has any more.
    fn tidy(&mut self) {
        let (cover, players) = (&self.cover, &self.players.list);
        self.covers.retain(|(name, _)| {
            cover.as_ref() == Some(name) || players.iter().any(|player| player.cover.as_ref() == Some(name))
        });
    }

    /// This is on the bar from now on.
    pub fn play(&mut self, playing: Option<Playing>) {
        self.cover = playing.as_ref().and_then(|playing| playing.cover.clone()).map(|cover| self.name(&cover));
        self.playing = playing;
        self.tidy();
    }

    fn app(&self) -> Option<&str> {
        self.playing.as_ref().map(|playing| playing.app_id.as_str())
    }

    fn list(&mut self, all: Vec<Player>) {
        let list = all.into_iter().map(|player| {
            let playing = player.playing;
            sheet::Player {
                cover: playing.cover.as_ref().map(|cover| self.name(cover)),
                icon: Some(program(&playing.app_id)),
                id: player.id,
                app: playing.app_id,
                title: playing.title,
                artist: playing.artist,
                album: player.album,
                playing: playing.playing,
                previous: player.previous,
                next: player.next,
                seek: player.seek,
                line: playing.timeline,
            }
        });
        let list = list.collect();
        let shown = self.playing.as_ref().map(|playing| playing.app_id.as_str());
        self.players.take(list, shown);
        self.tidy();
    }

    fn open(&mut self) {
        if let Some(given) = self.given.clone() {
            return self.list(given);
        }
        let (listed, log) = (self.host.clone(), self.host.clone());
        self.sessions = Some(Sessions::start(move |all| listed.post(Listed(all)), move |text| log.log(&text)));
    }

    /// Listens to the sound of an app, or to nothing.
    fn follow(&mut self, app: Option<String>) {
        if app == self.followed {
            return;
        }
        let audio = self.audio.get_or_insert_with(|| {
            let (host, log, heard) = (self.host.clone(), self.host.clone(), self.heard.clone());
            let report = move |heights| {
                heard.fetch_add(1, Ordering::Relaxed);
                host.heights(heights);
            };
            Audio::start(report, move |text| log.log(&text))
        });
        audio.follow(app.clone());
        self.followed = app;
    }

    /// Has the one on the bar do this, by one of Quartz's keys or a click there.
    fn send(&self, key: &str, command: Command) {
        if !self.host.pretend(&format!("keys.{key}"))
            && let Some(watch) = &self.watch
        {
            watch.send(command);
        }
    }

    fn control(&self, which: Control) {
        match which {
            Control::Previous => self.send("previous", Command::Previous),
            Control::Play => self.send("playPause", Command::Toggle),
            Control::Next => self.send("next", Command::Next),
        }
    }

    /// The same for one on the flyout. In a test it's only written down, and shows as if it were done.
    fn tell(&mut self, does: &str, id: &str, command: Command) {
        if !self.host.pretend(does) {
            if let Some(sessions) = &self.sessions {
                sessions.send(id, command);
            }
        } else if command == Command::Toggle
            && let Some(player) = self.players.list.iter_mut().find(|player| player.id == id)
        {
            player.playing = !player.playing;
        }
    }

    fn show(&mut self, does: &str, id: &str) {
        let Some(app) = self.players.find(id).map(|player| player.app.clone()) else {
            return;
        };
        if !self.host.pretend(does) {
            if let Some(watch) = &self.watch {
                watch.pick(&app);
            }
        } else if let Some(one) = self.given.iter().flatten().find(|one| one.id == id) {
            self.play(Some(one.playing.clone()));
        }
    }

    fn click(&mut self, does: &str) {
        if does == "open" {
            return self.host.open_flyout();
        }
        let Some((what, id)) = does.split_once(' ') else {
            return;
        };
        match what {
            "play" => self.tell(does, id, Command::Toggle),
            "previous" => self.tell(does, id, Command::Previous),
            "next" => self.tell(does, id, Command::Next),
            "show" => self.show(does, id),
            _ => {}
        }
    }

    fn seek(&mut self, id: &str, to: f64, done: bool) {
        let now = self.now();
        if let Some(to) = self.players.send(id, to, done, now).filter(|_| done)
            && !self.host.pretend(&format!("seek {id} {to:.0}"))
            && let Some(sessions) = &self.sessions
        {
            sessions.seek(id, to);
        }
    }
}

impl Widget for Media {
    fn options(&mut self, options: &Value) {
        let is = |key: &str| options[key] == true;
        let named = |key: &str| options[key].as_str().unwrap_or_default();
        self.like = Like {
            style: json::from_value(options["style"].clone()).unwrap_or_default(),
            icon: is("appIcon"),
            scroll: is("scrollSessions"),
            art: match named("albumArt") {
                "off" => AlbumArt::Off,
                "small" => AlbumArt::Small,
                "large" => AlbumArt::Large,
                _ => AlbumArt::Background,
            },
            progress: match named("progress") {
                "wave" => Progress::Wave,
                "bars" => Progress::Bars,
                _ => Progress::Line,
            },
            bars: is("equalizer"),
            follow: is("liveEqualizer"),
            cover: json::from_value(options["barArt"].clone()).unwrap_or_default(),
            spin: is("barArtSpin"),
            spin_all: is("barArtSpinAll"),
        };
    }

    fn animated(&mut self, on: bool) {
        self.animated = on;
    }

    fn wanted(&mut self, on_bar: bool, open: bool) {
        if self.watch.is_none() && self.given.is_none() {
            let (now, log) = (self.host.clone(), self.host.clone());
            self.watch = Some(Watch::start(move |playing| now.post(Now(playing)), move |text| log.log(&text)));
        }
        let follows = on_bar && self.like.bars && self.like.follow && self.animated;
        let app = self.playing.as_ref().filter(|playing| follows && playing.playing);
        self.follow(app.map(|playing| playing.app_id.clone()));
        if !open {
            if self.players.known || self.sessions.is_some() {
                (self.sessions, self.players) = (None, Players::default());
                self.tidy();
            }
        } else if !self.players.known && self.sessions.is_none() {
            self.open();
        }
    }

    fn told(&mut self, news: News) {
        let news = match news.downcast::<Now>() {
            Ok(now) => return self.play(now.0),
            Err(news) => news,
        };
        // They can still come after what wanted them has closed.
        if let Ok(listed) = news.downcast::<Listed>()
            && self.sessions.is_some()
        {
            self.list(listed.0);
        }
    }

    fn pictures(&self) -> Vec<(String, Arc<Picture>)> {
        self.covers.clone()
    }

    fn programs(&self) -> Vec<String> {
        self.players.list.iter().map(|player| player.app.clone()).collect()
    }

    fn face(&self) -> Option<Face> {
        let (playing, like) = (self.playing.as_ref()?, self.like);
        Some(Face::Track(Box::new(Track {
            of: playing.app_id.clone(),
            title: playing.title.clone(),
            playing: playing.playing,
            line: playing.timeline,
            style: like.style,
            picture: self.cover.clone(),
            cover: like.cover,
            spins: like.spin && (playing.music || like.spin_all),
            program: like.icon.then(|| playing.app_id.clone()),
            bars: like.bars.then_some(if like.follow { Bars::Follow } else { Bars::Dance }),
        })))
    }

    fn idle(&self) -> &'static str {
        "no player is open"
    }

    fn ready(&self) -> bool {
        self.players.known
    }

    fn going_on(&mut self) -> Option<u32> {
        let (ticks, now) = (clock::ticks(), self.now());
        self.players.settle(ticks, now);
        self.players.wait(ticks, now)
    }

    fn sheet(&self, rem: f32) -> Sheet {
        let style = sheet::Style { rem, art: self.like.art, progress: self.like.progress };
        self.players.sheet(style, self.app(), clock::ticks())
    }

    fn card(&self, rem: f32) -> Option<Sheet> {
        self.players.small(rem, self.app()?)
    }

    fn wheels(&self) -> bool {
        self.like.scroll
    }

    fn input(&mut self, input: Input) -> Done {
        match input {
            Input::Control(which) => self.control(which),
            Input::Middle | Input::Key("toggle") => self.control(Control::Play),
            Input::Key("next") => self.control(Control::Next),
            Input::Key("previous") => self.control(Control::Previous),
            Input::Wheel(steps) if steps != 0 && self.like.scroll && !self.host.pretend("another player") => {
                if let Some(watch) = &self.watch {
                    watch.step(-steps);
                }
            }
            Input::Act { does, middle: false } => self.click(does),
            Input::Slide { does, value, done } => {
                if let Some(id) = does.strip_prefix("seek ") {
                    self.seek(id, value.into(), done);
                }
            }
            _ => {}
        }
        Done::Nothing
    }

    fn status(&self) -> Value {
        let mut status = json!({
            "style": self.like.style,
            "listening": self.followed.is_some(),
            "equalizerUpdates": self.heard.load(Ordering::Relaxed),
        });
        if let Some(playing) = &self.playing {
            status["app"] = json!(playing.app_id);
            status["title"] = json!(playing.title);
            status["playing"] = json!(playing.playing);
            status["music"] = json!(playing.music);
            status["time"] = json!(playing.timeline.map(|line| line.text(clock::ticks(), playing.playing)));
            status["cover"] = json!(playing.cover.as_ref().map(|cover| [cover.original.0, cover.original.1]));
        }
        status
    }
}
