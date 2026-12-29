//! Opens and closes the flyouts, puts the state on them, and does what's clicked there.

use super::{App, Event, LOAD_EVERY, PRETENDING, TIP, system::STAND_IN_EVERY};
use crate::{
    flyout::{Anchor, Ask, CLOSE, Flyout, Input},
    front::Waiting,
    parts::Pictures,
};
use quartz_core::{
    calendar::{self, Calendar, Day},
    home::Do,
    flyout::{Act, Kind, Sheet},
    graph::History,
    layout::Hit,
    media::{self, Players},
    network::{self, Adapter, Reading},
    players::Timeline,
    settings::Item,
    sound::{Device, Form, Sound},
    tray::wire::Click,
};
use quartz_platform::{
    calendar::{Region, today},
    clock,
    devices::Devices,
    icons::Of,
    image,
    media::{Command, Playing},
    network::{Reader, Watch},
    sessions::{Player, Sessions},
};
use serde_json::Value;
use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};
use windows_core::Result;

/// The one that closed has faded out.
pub const GONE: usize = 13;

/// What was set last has been held on to for long enough.
pub const HELD: usize = 14;

/// Something on the player's flyout has gone on by itself.
pub const TICK: usize = 15;

/// One that will open once it's known what goes on it.
#[derive(Debug, PartialEq)]
pub struct Opening {
    kind: Kind,
    monitor: String,
    keyed: bool,
}

/// What the calendar's flyout goes by, while it's there.
pub struct Dates {
    pub today: Day,
    region: Region,
    view: Calendar,
}

/// Today. For tests, `QUARTZ_TODAY` has another date like `2026-12-27`, or names a file that holds one, which can be changed.
pub fn date() -> Day {
    let given = std::env::var("QUARTZ_TODAY").ok().and_then(|given| {
        let held = std::fs::read_to_string(&given);
        Day::parse(held.as_deref().unwrap_or(&given))
    });
    given.unwrap_or_else(today)
}

/// For tests: the devices there are, from `QUARTZ_DEVICES`, as nothing should happen to the real ones.
fn stand_ins() -> Option<Vec<Device>> {
    let given: Vec<Value> = serde_json::from_str(&std::env::var("QUARTZ_DEVICES").ok()?).ok()?;
    let device = |given: &Value| {
        let text = |name: &str| given[name].as_str().unwrap_or_default().to_owned();
        Device {
            id: text("id"),
            name: text("name"),
            about: text("about"),
            form: match given["form"].as_str() {
                Some("headphones") => Form::Headphones,
                Some("screen") => Form::Screen,
                Some("plug") => Form::Plug,
                _ => Form::Usual,
            },
            input: given["input"] == true,
            percent: given["percent"].as_f64().unwrap_or_default() as f32,
            muted: given["muted"] == true,
            default: given["default"] == true,
        }
    };
    Some(given.iter().map(device).collect())
}

/// For tests: the network there is, from the file `QUARTZ_NETWORK` names, which can be changed, as the real one says
/// where this PC is. A `history` of rates there takes the place of what has been read.
pub fn stand_in_network() -> Option<String> {
    std::env::var("QUARTZ_NETWORK").ok()
}

/// With the rates from before as readings of their own.
fn network_from(file: &str) -> (Reading, Vec<Reading>) {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let given: Value = serde_json::from_str(&text).unwrap_or_default();
    let adapter = |given: &Value| {
        let text = |name: &str| given[name].as_str().unwrap_or_default().to_owned();
        let all = |name: &str| {
            let all = given[name].as_array().into_iter().flatten();
            all.filter_map(|one| one.as_str().map(str::to_owned))
                .collect()
        };
        let pair = |name: &str| given[name][0].as_u64().zip(given[name][1].as_u64());
        Adapter {
            name: text("name"),
            kind: match given["kind"].as_str() {
                Some("wired") => network::Kind::Wired,
                Some("wireless") => network::Kind::Wireless,
                Some("vpn") => network::Kind::Vpn,
                _ => network::Kind::Other,
            },
            main: given["main"] == true,
            ipv4: all("ipv4"),
            gateway: all("gateway"),
            dns: all("dns"),
            link: pair("link"),
            totals: pair("totals"),
            bars: given["bars"].as_u64().map(|bars| bars as u8),
        }
    };
    let rate = |of: &Value| of.as_f64().unwrap_or_default();
    let history = given["history"].as_array().into_iter().flatten();
    let reading = Reading {
        adapters: given["adapters"]
            .as_array()
            .into_iter()
            .flatten()
            .map(adapter)
            .collect(),
        down: rate(&given["down"]),
        up: rate(&given["up"]),
    };
    let past = history.map(|one| Reading {
        down: rate(&one[0]),
        up: rate(&one[1]),
        ..Reading::default()
    });
    (reading, past.collect())
}

/// For tests: who's playing what, from `QUARTZ_PLAYING`, as nothing should happen to the real players. One of them, or several
/// with the one on the bar first.
pub fn stand_in_players() -> Vec<Player> {
    let given = std::env::var("QUARTZ_PLAYING").ok();
    let given = given.and_then(|text| serde_json::from_str(&text).ok());
    let given = match given {
        Some(Value::Array(several)) => several,
        Some(one) => vec![one],
        None => return Vec::new(),
    };
    let now = clock::ticks();
    let player = |given: &Value| {
        let text = |name: &str| given[name].as_str().unwrap_or_default().to_owned();
        let ticks = |name: &str| given[name].as_i64().unwrap_or_default() * 10_000_000;
        let cover = image::from_file(text("cover").as_ref(), 320, 320).ok();
        Player {
            id: text("app"),
            album: text("album"),
            previous: given["previous"] != false,
            next: given["next"] != false,
            seek: given["seek"] != false,
            playing: Playing {
                app_id: text("app"),
                title: text("title"),
                artist: text("artist"),
                playing: given["paused"] != true,
                music: true,
                cover: cover.map(Into::into),
                timeline: Timeline::of(ticks("position"), 0, ticks("end"), now, now),
            },
        }
    };
    given.iter().map(player).collect()
}

/// The section it opens from.
fn section(kind: Kind) -> Item {
    match kind {
        Kind::Volume => Item::Volume,
        Kind::Media => Item::Media,
        Kind::Network => Item::Network,
        Kind::System(item) => item,
        Kind::Power => Item::Power,
        Kind::Limits => Item::Limits,
        Kind::Tiling => Item::Workspaces,
        Kind::Tray => Item::Tray,
        Kind::Home => Item::Clock,
    }
}

/// What a click there opens. The middle button never opens anything.
pub fn opens(hit: Hit) -> Option<Kind> {
    match hit {
        Hit::Item(Item::Volume) => Some(Kind::Volume),
        Hit::Item(Item::Clock) => Some(Kind::Home),
        Hit::Item(Item::Network) => Some(Kind::Network),
        Hit::Item(Item::Power) => Some(Kind::Power),
        Hit::Item(Item::Tray) => Some(Kind::Tray),
        Hit::Item(Item::Limits) => Some(Kind::Limits),
        Hit::Layout => Some(Kind::Tiling),
        Hit::Item(item @ (Item::Cpu | Item::Memory | Item::Disk | Item::Battery)) => {
            Some(Kind::System(item))
        }
        Hit::Title => Some(Kind::Media),
        _ => None,
    }
}

/// Whether tests keep the focus where it is. It takes one that says so for it to move.
pub(super) fn quiet() -> bool {
    match std::env::var("QUARTZ_FLYOUTS") {
        Ok(how) => how != "focus",
        Err(_) => PRETENDING.get() || std::env::var_os("QUARTZ_SETTINGS_MONITOR").is_some(),
    }
}

impl App {
    /// What opens for a section of this bar: the clock's for the music too, while they're one piece.
    pub(super) fn flyout_of(&self, kind: Kind, at: usize) -> Kind {
        let joined = |at: usize| self.strips.get(at).is_some_and(|s| s.bar.is_joined());
        match kind {
            Kind::Media if joined(at) => Kind::Home,
            _ => kind,
        }
    }

    /// Opens the flyout of a section of this bar, or closes it if it's there. One of another section goes away for it.
    pub(super) fn toggle_flyout(&mut self, kind: Kind, at: usize, keyed: bool) -> Result<()> {
        let Some(monitor) = self.strips.get(at).map(|strip| strip.screen.name.clone()) else {
            return Ok(());
        };
        let there = self.open_flyout();
        if there.is_some_and(|open| open.kind == kind && open.anchor.screen.name == monitor) {
            return self.close_flyout(true);
        }
        let wanted = Opening {
            kind,
            monitor,
            keyed,
        };
        if self.opening.take_if(|opening| *opening == wanted).is_none() {
            self.opening = Some(wanted);
            self.sources();
        }
        Ok(())
    }

    /// Opens the one that was asked for, once it's known what goes on it, so that it doesn't grow under the pointer.
    fn open_wanted(&mut self) -> Result<()> {
        let wanted = self.opening.as_ref().map(|opening| opening.kind);
        let known = matches!(wanted, Some(Kind::System(of)) if self.system_known(of));
        let tray = self.tray_known();
        let player = !self.home_plays() || self.players.known;
        let ready = |opening: &mut Opening| match opening.kind {
            Kind::Volume => self.sound.known,
            Kind::Media => self.players.known,
            Kind::Network => self.reading.is_some(),
            Kind::System(_) => known,
            Kind::Power => true,
            Kind::Limits => self.plans.known,
            Kind::Tiling => true,
            Kind::Tray => tray,
            Kind::Home => player && self.dates.is_some(),
        };
        let Some(Opening {
            kind,
            monitor,
            keyed,
        }) = self.opening.take_if(ready)
        else {
            return Ok(());
        };
        let mut strips = self.strips.iter();
        let at = strips.position(|strip| strip.screen.name == monitor);
        let Some((at, (anchor, island))) = at.and_then(|at| Some((at, self.anchor(kind, at)?)))
        else {
            return Ok(());
        };
        let theme = self.strips[at].bar.theme(island);
        let sheet = self.sheet(kind, &monitor);
        let send = Mutex::new((self.send)());
        let wish = move |id, wish| {
            let send = send.lock().unwrap_or_else(PoisonError::into_inner);
            send(Event::Flyout(Input::Wish(id, wish)));
        };
        let tools = (&self.mover, &self.painter);
        let mut flyout = Flyout::new(
            tools,
            &self.settings,
            theme,
            kind,
            anchor,
            sheet,
            keyed,
            wish,
        )?;
        self.tip = None;
        // The panel of the home section only has it while someone types there, or if a key opened it.
        if !quiet() && (kind != Kind::Home || keyed) {
            // One that opens after another, or while a game waits for the bar, gives the focus back to whoever had it first.
            let first = self.flyouts.last_mut().and_then(|old| old.before.take());
            let first = first.or_else(|| self.waiting.take().map(|(_, waiting)| waiting));
            let now = Waiting::send(unsafe { GetForegroundWindow() }, flyout.window);
            if now.is_none() {
                self.files.log("a flyout opened without the focus");
            }
            flyout.before = first.or(now);
        }
        self.close_flyout(false)?;
        self.flyouts.push(flyout);
        match kind {
            Kind::Tray => self.look_at_tray(),
            Kind::Home => self.home_opened(keyed),
            _ => {}
        }
        Ok(())
    }

    /// Has what goes on a flyout looked up only while one that shows it is there or about to be.
    fn sources(&mut self) {
        let open = self.open_flyout().map(|open| open.kind);
        let wanted =
            |kind| open == Some(kind) || self.opening.as_ref().is_some_and(|o| o.kind == kind);
        let players = wanted(Kind::Media) || wanted(Kind::Home) && self.home_plays();
        let sound = wanted(Kind::Volume);
        let both = [open, self.opening.as_ref().map(|opening| opening.kind)];
        let system = both.into_iter().filter_map(|kind| match kind {
            Some(Kind::System(of)) => Some(of),
            _ => None,
        });
        let system: Vec<_> = system.collect();
        if !wanted(Kind::Network) {
            (self.network, self.reading) = (None, None);
        } else if self.network.is_none() {
            self.network = Some(self.watch_network());
        }
        if !wanted(Kind::Home) {
            self.dates = None;
        } else if self.dates.is_none() {
            self.dates = Some(Dates {
                today: date(),
                region: Region::read(self.settings.clock.use24h),
                view: Calendar::default(),
            });
        }
        let home = wanted(Kind::Home);
        let limits = wanted(Kind::Limits);
        self.open_calendars(home);
        self.open_limits(limits);
        self.system_sources(&system);
        if !sound {
            (self.devices, self.sound) = (None, Sound::default());
        } else if !self.sound.known && self.devices.is_none() {
            if let Some(devices) = stand_ins() {
                self.sound.take(devices, self.mover.now());
            } else {
                let (send, log) = ((self.send)(), self.files.clone());
                self.devices = Some(Devices::start(
                    move |all| send(Event::Devices(all)),
                    move |text| log.log(&text),
                ));
            }
        }
        if !players {
            (self.sessions, self.players) = (None, Players::default());
            self.covers.clear();
        } else if !self.players.known && self.sessions.is_none() {
            let given = stand_in_players();
            if given.is_empty() {
                let (send, log) = ((self.send)(), self.files.clone());
                self.sessions = Some(Sessions::start(
                    move |all| send(Event::Players(all)),
                    move |text| log.log(&text),
                ));
            } else {
                self.take_players(given);
            }
        }
    }

    /// As often as the bar measures, which fills the same graph.
    fn watch_network(&self) -> Watch {
        let send = (self.send)();
        let send = move |(reading, past)| send(Event::Network(reading, past));
        match stand_in_network() {
            Some(file) => Watch::start(STAND_IN_EVERY, move || network_from(&file), send),
            None => {
                let mut reader = Reader::default();
                let every = Duration::from_millis(LOAD_EVERY.into());
                Watch::start(every, move || (reader.read(), Vec::new()), send)
            }
        }
    }

    pub(super) fn take_network(&mut self, reading: Reading, past: Vec<Reading>) {
        // It can still come after what wanted it has closed.
        if self.network.is_none() {
            return;
        }
        let now = self.mover.now();
        if !past.is_empty() {
            // As if read at the usual times, up to now.
            self.traffic = History::default();
            let every = f64::from(LOAD_EVERY) / 1000.0;
            let count = past.len();
            for (at, one) in past.into_iter().enumerate() {
                let ago = (count - 1 - at) as f64 * every;
                self.traffic.push(now - ago, [one.down, one.up]);
            }
        } else if !self.wanted.network || stand_in_network().is_some() {
            self.traffic.push(now, [reading.down, reading.up]);
        }
        self.reading = Some(reading);
    }

    pub(super) fn take_players(&mut self, all: Vec<Player>) {
        self.covers.clear();
        let mut list = Vec::new();
        for Player {
            id,
            playing,
            album,
            previous,
            next,
            seek,
        } in all
        {
            // One of another track has another name, or it would stay as it is.
            let cover = playing.cover.map(|cover| {
                let key = format!("{id} {:p}", Arc::as_ptr(&cover));
                self.covers.insert(key.clone(), cover);
                key
            });
            list.push(media::Player {
                id,
                app: playing.app_id,
                title: playing.title,
                artist: playing.artist,
                album,
                playing: playing.playing,
                previous,
                next,
                seek,
                line: playing.timeline,
                cover,
                icon: None,
            });
        }
        let shown = self.state.playing.as_ref();
        self.players
            .take(list, shown.map(|playing| playing.app_id.as_str()));
    }

    /// Whether the panel of the home section has a player on it.
    fn home_plays(&self) -> bool {
        self.settings.home.player && self.state.playing.is_some()
    }

    /// Puts the icons on the players that have come in since, and wakes up again when one of them has gone on.
    fn follow_players(&mut self) {
        let (ticks, now) = (clock::ticks(), self.mover.now());
        self.players.settle(ticks, now);
        for player in &mut self.players.list {
            let icon = self.state.icons.get(&Of::Player(player.app.clone()));
            player.icon = icon.and_then(Option::as_ref).map(|icon| {
                let key = format!("icon {}", player.app);
                self.covers.insert(key.clone(), icon.clone());
                key
            });
        }
        // Only the player's own shows how far it is.
        let shown = self
            .open_flyout()
            .is_some_and(|open| open.kind == Kind::Media);
        let wait = self.players.wait(ticks, now).filter(|_| shown);
        unsafe {
            match wait {
                Some(wait) => _ = SetTimer(Some(self.window), TICK, wait, None),
                None => _ = KillTimer(Some(self.window), TICK),
            }
        }
    }

    /// Follows the state: opens what can be opened by now, and puts what's new on what's open.
    pub(super) fn show_flyouts(&mut self) -> Result<()> {
        self.follow_players();
        self.open_wanted()?;
        self.show_flyout()?;
        self.sources();
        self.unfold_tray()?;
        // What was set is held on to for a moment, and then Windows is believed again.
        if let Some(devices) = &self.devices
            && self
                .sound
                .wait(self.mover.now())
                .is_some_and(|wait| wait <= 0.0)
        {
            self.sound.believe();
            devices.ask();
        }
        Ok(())
    }

    pub(super) fn open_flyout(&self) -> Option<&Flyout> {
        self.flyouts.last().filter(|flyout| flyout.is_open())
    }

    /// With `back`, whoever had the focus before gets it again.
    pub(super) fn close_flyout(&mut self, back: bool) -> Result<()> {
        let Some(flyout) = self.flyouts.last_mut().filter(|flyout| flyout.is_open()) else {
            return Ok(());
        };
        let window = flyout.window;
        let (power, home) = (flyout.kind == Kind::Power, flyout.kind == Kind::Home);
        flyout.close()?;
        self.tip = None;
        self.master_dragged = None;
        let before = flyout.before.take().filter(|_| back);
        unsafe { SetTimer(Some(self.window), GONE, (CLOSE * 1000.0) as u32 + 40, None) };
        if let Some(gone) = before.and_then(|before| before.end(window)) {
            self.files
                .log("a game was minimized by a flyout, and brought back");
            self.impatient = Some(gone);
        }
        if power {
            self.leave_power();
        }
        if home {
            self.home_closed();
        }
        self.drop_icon(false);
        Ok(())
    }

    /// Takes away the ones that have faded out.
    pub(super) fn drop_flyouts(&mut self) {
        self.flyouts.retain(|flyout| {
            let since = flyout.closed.map(|closed| closed.elapsed().as_secs_f64());
            since.is_none_or(|since| since < CLOSE)
        });
        if self.flyouts.iter().all(Flyout::is_open) {
            unsafe { _ = KillTimer(Some(self.window), GONE) };
        }
    }

    fn anchor(&self, kind: Kind, at: usize) -> Option<(Anchor, usize)> {
        let strip = self.strips.get(at)?;
        // A key can open it without its section on the bar.
        let there = strip.bar.anchor(section(kind), kind == Kind::Tiling);
        let (island, sides, middle) = there.or_else(|| {
            let spots = strip.bar.spots();
            let (island, rect) = spots.get(spots.len() / 2)?;
            let middle = (rect.left + rect.right) / 2;
            Some((*island, (rect.top, rect.bottom), middle))
        })?;
        let anchor = Anchor {
            screen: strip.screen.clone(),
            island: sides,
            middle,
        };
        Some((anchor, island))
    }

    pub(super) fn calendar_sheet(&self) -> Sheet {
        let style = calendar::Style {
            rem: self.settings.theme.font_size,
            first_day: self.settings.clock.first_day,
            week_numbers: self.settings.clock.week_numbers,
        };
        let sheet = self.dates.as_ref().map(|dates| {
            let Dates {
                today,
                region,
                view,
            } = dates;
            let days = view.days(style.first_day, *today, region);
            let events = self.events(days).unwrap_or_default();
            view.sheet(style, *today, region, Some(self.agenda(&events)))
        });
        sheet.unwrap_or_default()
    }

    fn sheet(&self, kind: Kind, monitor: &str) -> (Sheet, Pictures) {
        let rem = self.settings.theme.font_size;
        match kind {
            Kind::Tray => self.tray_sheet(),
            Kind::Home => self.home_sheet(monitor),
            Kind::Volume => (
                self.sound.sheet(rem, self.settings.volume.wave),
                Pictures::default(),
            ),
            Kind::Media => {
                let style = media::Style {
                    rem,
                    art: self.settings.media.album_art,
                    wave: self.settings.media.progress_wave,
                };
                let shown = self.state.playing.as_ref();
                let shown = shown.map(|playing| playing.app_id.as_str());
                let sheet = self.players.sheet(style, shown, clock::ticks());
                (sheet, self.covers.clone())
            }
            Kind::Network => {
                let units = self.settings.network.units;
                let sheet = self.reading.as_ref();
                let sheet = sheet.map(|reading| network::sheet(reading, &self.traffic, rem, units));
                (sheet.unwrap_or_default(), Pictures::default())
            }
            Kind::System(item) => {
                let sheet = self.system_sheet(item);
                (sheet.unwrap_or_default(), Pictures::default())
            }
            Kind::Power => (self.power_sheet(), Pictures::default()),
            Kind::Limits => (self.limits_sheet(), Pictures::default()),
            Kind::Tiling => (self.tiling_sheet(monitor), Pictures::default()),
        }
    }

    /// Puts the state on the one that's open. It stays where it is while the bar moves, unless that's built again.
    pub(super) fn show_flyout(&mut self) -> Result<()> {
        let Some(open) = self.open_flyout() else {
            return Ok(());
        };
        let (kind, anchor) = (open.kind, open.anchor.clone());
        let mut strips = self.strips.iter();
        let at = strips.position(|strip| strip.screen.name == anchor.screen.name);
        let Some((at, (now, island))) = at.and_then(|at| Some((at, self.anchor(kind, at)?))) else {
            return self.close_flyout(true);
        };
        let still = (now.screen == anchor.screen) && now.island == anchor.island;
        let anchor = if still { anchor } else { now };
        let theme = self.strips[at].bar.theme(island);
        let sheet = self.sheet(kind, &anchor.screen.name);
        if let Some(open) = self.flyouts.last_mut() {
            open.update(&self.settings, theme, anchor, sheet)?;
        }
        Ok(())
    }

    /// Something happened on one, or a program asks for it without knowing the window.
    pub(super) fn flyout_input(&mut self, window: HWND, input: Input) -> Result<()> {
        let ours = |open: &Flyout| [open.window, self.window].contains(&window);
        if !self.open_flyout().is_some_and(ours) {
            return Ok(());
        }
        if let Some(done) = self.home_input(&input) {
            return done;
        }
        let Some(open) = self.flyouts.last_mut() else {
            return Ok(());
        };
        let on = open.tip().map(|(id, ..)| id.to_owned());
        let (home, down) = (open.kind == Kind::Home, matches!(input, Input::Down(..)));
        let ask = open.input(input)?;
        // Another tip has to be waited for again.
        let now = open.tip().map(|(id, ..)| id.to_owned());
        if now != on {
            self.tip = None;
            self.rest(now.is_some());
            let icon = now.as_deref().and_then(|id| id.strip_prefix("icon "));
            if let Some(key) = icon {
                self.click_on_sheet(key, Click::Hover);
            }
        }
        if home && self.home_asked(&ask, down)? {
            return Ok(());
        }
        // Moving over it changes nothing of what's on it.
        let used = home && ask.is_some();
        match ask {
            Some(Ask::Close(back)) => self.close_flyout(back)?,
            Some(Ask::Do(act)) => self.act_on(act),
            Some(Ask::Set(act, value, done)) => self.set_on(act, value, done),
            Some(Ask::Click(key, click)) => self.click_on_sheet(&key, click),
            Some(Ask::Nudge(key, way)) => self.nudge_icon(&key, way),
            Some(Ask::Carry(key, at)) => {
                if self.carry_icon(key, at) {
                    self.show_flyout()?;
                }
            }
            Some(Ask::Place(..) | Ask::Word(..)) => {}
            Some(Ask::Drop) => self.drop_icon(true),
            Some(Ask::Back) => self.drop_icon(false),
            None => {}
        }
        if used { self.home_used() } else { Ok(()) }
    }

    /// In a test it's only written down, and shows as if it were done.
    fn act_on(&mut self, act: Act) {
        match act {
            Act::Tray(key) => self.click_on_sheet(&key, Click::Key),
            Act::Home(does) => self.act_home(does),
            Act::Quiet(file) => self.quiet_capture(&file),
            Act::Mute(id) => {
                let on = self.sound.mute(&id);
                if self.pretend(&format!("mute {id}")) {
                    return;
                }
                if let Some((devices, on)) = self.devices.as_ref().zip(on) {
                    devices.mute(&id, on);
                }
            }
            Act::Use(id) => {
                if self.sound.choose(&id)
                    && !self.pretend(&format!("use {id}"))
                    && let Some(devices) = &self.devices
                {
                    devices.choose(&id);
                }
            }
            Act::Unfold(list) => self.sound.unfold(&list),
            Act::Play(id) => self.tell_player("play", &id, Command::Toggle),
            Act::Previous(id) => self.tell_player("previous", &id, Command::Previous),
            Act::Next(id) => self.tell_player("next", &id, Command::Next),
            Act::Player => {
                let of = self
                    .open_flyout()
                    .map(|open| open.anchor.screen.name.clone());
                let at = self
                    .strips
                    .iter()
                    .position(|strip| Some(&strip.screen.name) == of.as_ref());
                if let Some(at) = at {
                    self.try_flyout(|app| app.toggle_flyout(Kind::Media, at, false));
                }
            }
            Act::Show(id) => {
                let Some(app) = self.players.find(&id).map(|player| player.app.clone()) else {
                    return;
                };
                if self.pretend(&format!("show {id}")) {
                    let given = stand_in_players().into_iter().find(|one| one.id == id);
                    self.state.playing = given.map(|one| one.playing).or(self.state.playing.take());
                } else {
                    self.media.pick(&app);
                }
            }
            Act::Month(months) => {
                if let Some(dates) = &mut self.dates {
                    dates.view.turn(months, dates.today);
                }
            }
            Act::Day(number) => {
                if let Some(dates) = &mut self.dates {
                    dates.view.pick(Day::from_number(number));
                }
                // One in the editor goes to that day.
                self.act_home(Do::MoveEvent(number));
            }
            Act::Today => {
                if let Some(dates) = &mut self.dates {
                    dates.view.back();
                }
            }
            Act::Power(action) => self.choose_power(action),
            Act::Stay => self.cancel_power(),
            Act::Layout(_)
            | Act::TileHere(_)
            | Act::Tiling
            | Act::ResetWindows
            | Act::UseDefault
            | Act::TilingSettings => self.act_on_tiling(act),
            Act::Level(_) | Act::Seek(_) | Act::MasterSize => {}
        }
    }

    fn tell_player(&mut self, name: &str, id: &str, command: Command) {
        if self.pretend(&format!("{name} {id}")) {
            let mut players = self.players.list.iter_mut();
            if let Some(player) =
                players.find(|player| player.id == id && command == Command::Toggle)
            {
                player.playing = !player.playing;
            }
        } else if let Some(sessions) = &self.sessions {
            sessions.send(id, command);
        }
    }

    fn set_on(&mut self, act: Act, value: f32, done: bool) {
        if act == Act::MasterSize {
            return self.set_master_size(value, done);
        }
        if let Act::Seek(id) = &act {
            let to = self.players.send(id, value.into(), done, self.mover.now());
            if let Some(to) = to.filter(|_| done)
                && !self.pretend(&format!("seek {id} {to:.0}"))
                && let Some(sessions) = &self.sessions
            {
                sessions.seek(id, to);
            }
            return;
        }
        let Act::Level(id) = act else {
            return;
        };
        let Some((percent, heard)) = self.sound.set(&id, value, self.mover.now()) else {
            return;
        };
        if self.pretend(&format!("level {id} {percent}")) {
            return;
        }
        if let Some(devices) = &self.devices {
            devices.set(&id, percent);
            if heard {
                devices.mute(&id, false);
            }
            unsafe { SetTimer(Some(self.window), HELD, 520, None) };
        }
    }

    /// Says what a button with only a sign on it does.
    pub(super) fn show_flyout_tip(&mut self) -> Result<()> {
        let said = self
            .open_flyout()
            .and_then(|open| Some((open, open.tip()?)));
        let Some((open, (_, text, place))) = said else {
            self.tip = None;
            return Ok(());
        };
        let text = self.home_tip(text);
        if self.tip.as_ref().is_none_or(|(_, tip)| tip.text != text) {
            let tip = open.show_tip(TIP, text, place)?;
            self.tip = Some((open.anchor.screen.name.clone(), tip));
        }
        Ok(())
    }

    pub(super) fn report_flyout(&self) -> Option<Value> {
        self.open_flyout().map(Flyout::report)
    }
}
