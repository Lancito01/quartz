//! Every player there is, and the flyout that works them.

use quartz_widget::{
    Host, Rect, Timeline,
    flyout::{Act, Ink, Look, Part, Plate, Role, Sheet, Sign, Slide},
    lay::{APART, CORNER, Column, PAD, SMALL, TITLE, aligned, part, press, text},
};

/// Where the covers are on the flyout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AlbumArt {
    Off,
    Small,
    Large,
    /// Behind it all.
    #[default]
    Background,
}

impl AlbumArt {
    pub const ALL: [Self; 4] = [Self::Off, Self::Small, Self::Large, Self::Background];
}

/// How far it is on the flyout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Progress {
    #[default]
    Line,
    /// One that flows while it plays.
    Wave,
    /// Bars of many heights.
    Bars,
}

impl Progress {
    pub const ALL: [Self; 3] = [Self::Line, Self::Wave, Self::Bars];
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Player {
    pub id: String,
    /// The app, as Windows knows it. Two players can be of the same one.
    pub app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    /// What it lets others do.
    pub previous: bool,
    pub next: bool,
    pub seek: bool,
    pub line: Option<Timeline>,
    /// What the pictures are known by, if it has them.
    pub cover: Option<String>,
    pub icon: Option<String>,
}

/// How long a player has to get to where someone sent it, in seconds, and how close to that is there.
const HELD: f64 = 2.5;
const THERE: f64 = 1.5;

/// Where someone is sending a player.
#[derive(Clone, Debug)]
struct Sent {
    id: String,
    to: f64,
    /// Until when that shows, whatever the player says. None while it's dragged.
    until: Option<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct Players {
    pub list: Vec<Player>,
    /// Whether Windows has said which there are.
    pub known: bool,
    sent: Option<Sent>,
}

/// How the flyout looks.
#[derive(Clone, Copy, Debug)]
pub struct Style {
    /// The font size.
    pub rem: f32,
    pub art: AlbumArt,
    pub progress: Progress,
}

impl Players {
    /// Takes over what Windows says. They stay in the order they were first seen in, starting with the one on the bar.
    pub fn take(&mut self, mut list: Vec<Player>, shown: Option<&str>) {
        let before = |player: &Player| {
            let at = self.list.iter().position(|old| old.id == player.id);
            at.unwrap_or(self.list.len())
        };
        list.sort_by_key(|player| (before(player), Some(player.app.as_str()) != shown));
        (self.list, self.known) = (list, true);
    }

    pub fn find(&self, id: &str) -> Option<&Player> {
        self.list.iter().find(|player| player.id == id)
    }

    /// Moves it for the eye, and with `done` for good. Then it stays there for a while, or until the player has followed.
    pub fn send(&mut self, id: &str, to: f64, done: bool, now: f64) -> Option<f64> {
        let line = self.find(id).filter(|player| player.seek)?.line?;
        let to = to.clamp(0.0, line.end);
        self.sent = Some(Sent {
            id: id.into(),
            to,
            until: done.then_some(now + HELD),
        });
        Some(to)
    }

    /// Lets go of where someone sent a player, once it's there or won't get there.
    pub fn settle(&mut self, ticks: i64, now: f64) {
        let Some(Sent {
            id,
            to,
            until: Some(until),
        }) = &self.sent
        else {
            return;
        };
        let at = self.find(id).and_then(|player| {
            let line = player.line?;
            Some(line.position(ticks, player.playing))
        });
        if *until <= now || at.is_none_or(|at| (at - to).abs() < THERE) {
            self.sent = None;
        }
    }

    /// How long until something else shows without anyone doing anything, in milliseconds. None while nothing moves.
    pub fn wait(&self, ticks: i64, now: f64) -> Option<u32> {
        let playing = self.list.iter().filter(|player| player.playing);
        let lines = playing.filter_map(|player| player.line?.next(ticks, true));
        let sent = self.sent.as_ref().and_then(|sent| sent.until);
        let sent = sent.map(|until| ((until - now).max(0.0) * 1000.0) as u32 + 15);
        lines.chain(sent).min()
    }

    fn position(&self, player: &Player, line: &Timeline, ticks: i64) -> f64 {
        match &self.sent {
            Some(sent) if sent.id == player.id => sent.to,
            _ => line.position(ticks, player.playing),
        }
    }

    /// The flyout: a card for each. `shown` is the app that's on the bar.
    pub fn sheet(&self, style: Style, shown: Option<&str>, ticks: i64) -> Sheet {
        let mut column = Column::new(style.rem);
        let shown = self
            .list
            .iter()
            .position(|player| Some(player.app.as_str()) == shown);
        for (index, player) in self.list.iter().enumerate() {
            let on = (self.list.len() > 1).then_some(shown == Some(index));
            self.card(&mut column, player, style, on, ticks);
        }
        if self.list.is_empty() {
            column.nothing(Sign::Note, "Nothing is playing");
        }
        column.end()
    }

    /// The one of this app on the Home panel: only what it plays and its buttons.
    pub fn small(&self, rem: f32, app: &str) -> Option<Sheet> {
        let player = self.list.iter().find(|player| player.app == app)?;
        let column = &mut Column::new(rem);
        let (rem, pad) = (column.rem, PAD * column.rem);
        let id = |part: &str| format!("{} {part}", player.id);
        let tile = column.tile(PICTURE * rem + 2.0 * pad, APART);
        let look = match player.cover.clone() {
            Some(key) => Look::Backdrop { key, hint: true },
            None => Look::Tile { lit: false },
        };
        column.put(Part {
            name: "Open the player".into(),
            role: Role::Button,
            act: Some(Host::act("open")),
            ..part(&id("card"), tile, look)
        });
        let place = Rect::new(tile.x + pad, tile.y + pad, PICTURE * rem, PICTURE * rem);
        column.put(match player.cover.clone() {
            Some(key) => part(&id("cover"), place, Look::Picture { key }),
            None => {
                let icon = player.icon.clone();
                part(&id("icon"), place, Look::Badge { icon, small: false })
            }
        });
        let mut end = tile.end() - pad;
        for (name, (label, sign), there, act) in self.buttons(player).into_iter().rev() {
            if !there {
                continue;
            }
            let main = name == "play";
            let size = if main { PLAY } else { SKIP } * rem;
            let plate = if main { Plate::Solid } else { Plate::Bare };
            let y = tile.y + (tile.height - size) / 2.0;
            column.put(Part {
                name: format!("{label}: {}", player.title),
                role: Role::Button,
                act: Some(act),
                ..part(
                    &id(name),
                    Rect::new(end - size, y, size, size),
                    Look::Round { sign, plate },
                )
            });
            end -= size + 0.3 * rem;
        }
        let x = place.end() + 0.8 * rem;
        let width = end - x - 0.2 * rem;
        let artist = !player.artist.is_empty();
        let y = tile.y + (tile.height - (NAME + if artist { LINE } else { 0.0 }) * rem) / 2.0;
        let known = [&player.title, &player.artist].map(String::as_str);
        let known: Vec<_> = known.into_iter().filter(|line| !line.is_empty()).collect();
        let look = Look::Title {
            text: player.title.clone(),
            size: TITLE * rem,
        };
        column.put(Part {
            name: known.join(", "),
            role: Role::Text,
            ..part(&id("title"), Rect::new(x, y, width, NAME * rem), look)
        });
        if artist {
            let rect = Rect::new(x, y + NAME * rem, width, LINE * rem);
            column.put(part(
                &id("artist"),
                rect,
                text(&player.artist, SMALL * rem, Ink::Quiet),
            ));
        }
        Some(std::mem::replace(column, Column::new(rem)).end())
    }

    /// What it doesn't let others do isn't there.
    fn buttons(&self, player: &Player) -> [(&'static str, (&'static str, Sign), bool, Act); 3] {
        let toggle = if player.playing {
            ("Pause", Sign::Pause)
        } else {
            ("Play", Sign::Play)
        };
        let does = |what: &str| Host::act(format!("{what} {}", player.id));
        [
            (
                "previous",
                ("Previous", Sign::Previous),
                player.previous,
                does("previous"),
            ),
            ("play", toggle, true, does("play")),
            ("next", ("Next", Sign::Next), player.next, does("next")),
        ]
    }

    /// `on` is whether the bar shows this one, when there are others.
    fn card(
        &self,
        column: &mut Column,
        player: &Player,
        style: Style,
        on: Option<bool>,
        ticks: i64,
    ) {
        let Style { rem, progress, .. } = style;
        // One without a cover keeps its icon, whatever the setting.
        let (art, key) = match &player.cover {
            Some(key) if style.art != AlbumArt::Off => (style.art, Some(key.clone())),
            _ => (AlbumArt::Off, None),
        };
        let id = |part: &str| format!("{} {part}", player.id);
        let large = art == AlbumArt::Large;

        // The words, the line with the progress, and the buttons between the two times. A large cover is beside all of that,
        // and a small one beside the words.
        let lines = [&player.artist, &player.album].map(|line| !line.is_empty());
        let lines = lines.into_iter().filter(|there| *there).count() as f32;
        let words = (NAME + lines * LINE) * rem;
        let slider = player
            .line
            .map_or(0.0, |_| match progress {
                Progress::Bars => BARS,
                _ => RAIL,
            } * rem);
        let picture = match art {
            AlbumArt::Background => 0.0,
            AlbumArt::Off | AlbumArt::Small => PICTURE * rem,
            AlbumArt::Large => (words + slider + PLAY * rem).clamp(LARGE.0 * rem, LARGE.1 * rem),
        };
        let top = if large { words } else { words.max(picture) };
        let beside = top + slider + PLAY * rem;
        let pad = PAD * rem;
        let tile = column.tile(
            2.0 * pad + beside.max(if large { picture } else { 0.0 }),
            APART - 0.15,
        );
        let inside = Rect::new(
            tile.x + pad,
            tile.y + pad,
            tile.width - 2.0 * pad,
            tile.height - 2.0 * pad,
        );
        column.put(match key.clone() {
            Some(key) => {
                let hint = art != AlbumArt::Background;
                part(&id("card"), tile, Look::Backdrop { key, hint })
            }
            None => part(&id("card"), tile, Look::Tile { lit: false }),
        });

        let room = if large { inside.height } else { top };
        let place = Rect::new(
            inside.x,
            inside.y + (room - picture) / 2.0,
            picture,
            picture,
        );
        if let Some(on) = on {
            let height = if large {
                tile.height
            } else {
                pad + top - 0.1 * rem
            };
            let width = if large { pad + picture } else { tile.width };
            let rect = Rect::new(tile.x, tile.y, width, height);
            let name = format!("Show {} on the bar", player.title);
            let act = Host::act(format!("show {}", player.id));
            column.put(press(
                &id("show"),
                rect,
                tile,
                rem,
                name,
                Role::Choice(on),
                act,
            ));
        }
        let icon = |small| Look::Badge {
            icon: player.icon.clone(),
            small,
        };
        if let Some(key) = key.filter(|_| picture > 0.0) {
            column.put(part(&id("cover"), place, Look::Picture { key }));
        }
        // It says whose it is in the corner, unless that's what the picture is.
        let mark = if art == AlbumArt::Off {
            0.0
        } else {
            ICON * rem
        };
        let y = inside.y
            + if large {
                (inside.height - beside) / 2.0
            } else {
                0.0
            };
        let mut at = y + (top - words) / 2.0;
        column.put(if mark > 0.0 {
            let rect = Rect::new(
                inside.end() - mark,
                at + (NAME * rem - mark) / 2.0,
                mark,
                mark,
            );
            part(&id("icon"), rect, icon(true))
        } else {
            part(&id("icon"), place, icon(false))
        });

        let left = inside.x
            + if picture > 0.0 {
                picture + 0.8 * rem
            } else {
                0.0
            };
        let width = inside.end() - left;
        let beside_mark = if mark > 0.0 {
            width - mark - 0.5 * rem
        } else {
            width
        };
        let title = Look::Title {
            text: player.title.clone(),
            size: TITLE * rem,
        };
        let known = [&player.title, &player.artist, &player.album];
        let known: Vec<_> = known
            .into_iter()
            .filter(|line| !line.is_empty())
            .cloned()
            .collect();
        column.put(Part {
            name: known.join(", "),
            role: Role::Text,
            ..part(
                &id("title"),
                Rect::new(left, at, beside_mark, NAME * rem),
                title,
            )
        });
        at += NAME * rem;
        // Over a cover there's nothing to be quiet about.
        let ink = if art == AlbumArt::Background {
            Ink::Text
        } else {
            Ink::Quiet
        };
        for (name, line) in [("artist", &player.artist), ("album", &player.album)] {
            if !line.is_empty() {
                let rect = Rect::new(left, at, width, LINE * rem);
                column.put(part(&id(name), rect, text(line, SMALL * rem, ink)));
                at += LINE * rem;
            }
        }

        let x = if large { left } else { inside.x };
        let y = y + top + slider;
        if let Some(line) = &player.line {
            let position = self.position(player, line, ticks);
            let (now, end) = (Timeline::clock(position), Timeline::clock(line.end));
            let rect = Rect::new(x, y - slider, inside.end() - x, slider);
            let off = !player.playing;
            column.put(Part {
                name: format!("Position in {}", player.title),
                role: Role::Slider(Slide {
                    value: position as f32,
                    end: line.end as f32,
                    step: 5.0,
                    page: 30.0,
                    said: format!("{now} of {end}"),
                    still: true,
                }),
                act: player.seek.then(|| Host::act(format!("seek {}", player.id))),
                ..part(
                    &id("position"),
                    rect,
                    match progress {
                        Progress::Line => Look::Line,
                        Progress::Wave => Look::Flow { moving: !off },
                        Progress::Bars => Look::Wave { off },
                    },
                )
            });
            for (name, said, from, align) in [
                ("now", now, x, 0.0),
                ("end", end, inside.end() - TIME * rem, 1.0),
            ] {
                let rect = Rect::new(from, y, TIME * rem, PLAY * rem);
                let look = aligned(text(&said, SMALL * rem, ink), false, align);
                column.put(part(&id(name), rect, look));
            }
        }

        // What it doesn't let others do isn't offered, and play stays in the middle.
        let middle = (x + inside.end()) / 2.0;
        for ((name, (label, sign), there, act), side) in
            self.buttons(player).into_iter().zip([-1.0, 0.0, 1.0])
        {
            if !there {
                continue;
            }
            let main = side == 0.0;
            let size = if main { PLAY } else { SKIP } * rem;
            let x = middle + side * ((PLAY + SKIP) / 2.0 + 0.4) * rem - size / 2.0;
            let look = Look::Round {
                sign,
                plate: if main { Plate::Solid } else { Plate::Bare },
            };
            column.put(Part {
                name: format!("{label}: {}", player.title),
                role: Role::Button,
                act: Some(act),
                ..part(
                    &id(name),
                    Rect::new(x, y + (PLAY * rem - size) / 2.0, size, size),
                    look,
                )
            });
        }
        if on == Some(true) {
            let rect = Rect::new(
                tile.x + 0.27 * rem,
                tile.y + CORNER * rem,
                0.24 * rem,
                tile.height - 2.0 * CORNER * rem,
            );
            // It glides from one card to another.
            column.put(part("marker", rect, Look::Strip));
        }
    }
}

/// Lengths by the font size: lines of words, the two kinds of progress, and pictures.
const NAME: f32 = 1.55;
const LINE: f32 = 1.2;
const RAIL: f32 = 1.5;
const BARS: f32 = 2.5;
const TIME: f32 = 3.2;
const PICTURE: f32 = 3.4;
/// The least and the most a large cover measures.
const LARGE: (f32, f32) = (6.2, 7.4);
/// The app's.
const ICON: f32 = 1.3;
const PLAY: f32 = 2.4;
const SKIP: f32 = 2.1;
