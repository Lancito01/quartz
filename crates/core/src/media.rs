//! Every player there is, and the flyout that works them.

use crate::{
    flyout::{Act, Ink, Look, Part, Plate, Role, Sheet, Sign, Slide},
    lay::{APART, CORNER, Column, PAD, SMALL, TITLE, aligned, part, press, text},
    panel::Rect,
    players::{Timeline, clock},
    settings::{AlbumArt, Progress},
};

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

    /// The one of this app on something else's sheet: only what it plays and its buttons.
    pub fn small(&self, column: &mut Column, app: &str) -> bool {
        let Some(player) = self.list.iter().find(|player| player.app == app) else {
            return false;
        };
        let (rem, pad) = (column.rem, PAD * column.rem);
        let id = |part: &str| format!("{} {part}", player.id);
        let tile = column.tile(PICTURE * rem + 2.0 * pad, APART);
        column.put(match player.cover.clone() {
            Some(key) => part(&id("card"), tile, Look::Backdrop { key, hint: true }),
            None => part(&id("card"), tile, Look::Tile { lit: false }),
        });
        let Some(card) = column.sheet.parts.last_mut() else {
            return false;
        };
        (card.name, card.role) = ("Open the player".into(), Role::Button);
        card.act = Some(Act::Player);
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
        true
    }

    /// What it doesn't let others do isn't there.
    fn buttons(&self, player: &Player) -> [(&'static str, (&'static str, Sign), bool, Act); 3] {
        let toggle = if player.playing {
            ("Pause", Sign::Pause)
        } else {
            ("Play", Sign::Play)
        };
        let id = || player.id.clone();
        [
            (
                "previous",
                ("Previous", Sign::Previous),
                player.previous,
                Act::Previous(id()),
            ),
            ("play", toggle, true, Act::Play(id())),
            ("next", ("Next", Sign::Next), player.next, Act::Next(id())),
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
            let act = Act::Show(player.id.clone());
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
            let (now, end) = (clock(position), clock(line.end));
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
                }),
                act: player.seek.then(|| Act::Seek(player.id.clone())),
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

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: i64 = 10_000_000;

    fn player(id: &str) -> Player {
        Player {
            id: id.into(),
            app: id.into(),
            title: format!("Song of {id}"),
            artist: "Someone".into(),
            album: "An album".into(),
            playing: true,
            previous: true,
            next: true,
            seek: true,
            line: Timeline::of(60 * SECOND, 0, 200 * SECOND, 100 * SECOND, 100 * SECOND),
            cover: Some(format!("cover {id}")),
            icon: None,
        }
    }

    fn players(ids: &[&str]) -> Players {
        let mut players = Players::default();
        players.take(ids.iter().map(|id| player(id)).collect(), Some("b"));
        players
    }

    fn style(art: AlbumArt) -> Style {
        Style {
            rem: 14.0,
            art,
            progress: Progress::Line,
        }
    }

    #[test]
    fn they_stay_in_their_order_with_the_one_on_the_bar_first() {
        let mut players = players(&["a", "b"]);
        let order = |players: &Players| {
            let ids = players.list.iter().map(|player| player.id.as_str());
            ids.collect::<Vec<_>>().join(" ")
        };
        assert_eq!(order(&players), "b a");
        players.take(["new", "a", "b"].map(player).to_vec(), Some("a"));
        assert_eq!(order(&players), "b a new");
        players.take(vec![player("new")], None);
        assert_eq!(order(&players), "new");
    }

    #[test]
    fn a_seek_shows_until_the_player_has_followed() {
        let mut players = players(&["a", "b"]);
        let ticks = 100 * SECOND;
        let at = |players: &Players, id: &str| {
            let sheet = players.sheet(style(AlbumArt::Off), None, ticks);
            sheet
                .find(&format!("{id} position"))
                .unwrap()
                .slide()
                .unwrap()
                .value
        };
        assert_eq!(players.wait(ticks, 0.0), Some(1015));
        // While it's dragged it stays, however long that takes.
        assert_eq!(players.send("a", 150.0, false, 0.0), Some(150.0));
        players.settle(ticks, 99.0);
        assert_eq!((at(&players, "a"), at(&players, "b")), (150.0, 60.0));
        assert_eq!(players.send("a", 900.0, true, 99.0), Some(200.0));
        players.settle(ticks, 101.0);
        assert_eq!(at(&players, "a"), 200.0);
        // It never came.
        players.settle(ticks, 101.6);
        assert_eq!(at(&players, "a"), 60.0);
        // And here it did.
        players.send("a", 120.0, true, 0.0);
        let mut there = player("a");
        there.line = Timeline::of(121 * SECOND, 0, 200 * SECOND, ticks, ticks);
        players.take(vec![there, player("b")], None);
        players.settle(ticks, 0.1);
        assert_eq!(at(&players, "a"), 121.0);

        // One that doesn't let anyone can't be sent, and nothing has to be waited for while all stand still.
        for player in &mut players.list {
            (player.seek, player.playing) = (false, false);
        }
        assert_eq!(players.send("a", 1.0, true, 0.0), None);
        assert_eq!(players.send("gone", 1.0, true, 0.0), None);
        assert_eq!(players.wait(ticks, 0.0), None);
        let sheet = players.sheet(style(AlbumArt::Off), None, ticks);
        assert_eq!(sheet.find("a position").unwrap().act, None);
    }

    #[test]
    fn every_card_has_its_place_in_every_look() {
        let mut all = players(&["a", "b", "c", "live"]);
        all.list[2].cover = None;
        all.list[2].previous = false;
        all.list[3] = Player {
            artist: String::new(),
            album: String::new(),
            line: None,
            ..player("live")
        };
        for art in AlbumArt::ALL.iter().copied() {
            for progress in Progress::ALL.iter().copied() {
                let look = Style {
                    progress,
                    ..style(art)
                };
                let sheet = all.sheet(look, Some("b"), 0);
                let clicks: Vec<_> = sheet.parts.iter().filter(|p| p.act.is_some()).collect();
                // To show it, the position, and three buttons for each, but for what two of them don't have.
                assert_eq!(clicks.len(), 18, "{art:?}");
                for (index, one) in clicks.iter().enumerate() {
                    let rect = one.rect;
                    assert!(rect.x > 0.0 && rect.end() < sheet.width, "{}", one.id);
                    assert!(rect.bottom() < sheet.height, "{}", one.id);
                    for other in &clicks[index + 1..] {
                        let o = other.rect;
                        let apart = o.x >= rect.end()
                            || rect.x >= o.end()
                            || o.y >= rect.bottom()
                            || rect.y >= o.bottom();
                        assert!(apart, "{art:?}: {} is over {}", one.id, other.id);
                    }
                }
                let look = |id: &str| sheet.find(id).map(|part| &part.look);
                // The one without a cover has its icon in any look.
                assert!(matches!(
                    look("c icon"),
                    Some(Look::Badge { small: false, .. })
                ));
                assert_eq!(
                    look("b cover").is_some(),
                    matches!(art, AlbumArt::Small | AlbumArt::Large)
                );
                // Its colours are on the card with any cover, and all of it only as the ground.
                let behind = match look("b card") {
                    Some(Look::Backdrop { hint, .. }) => Some(!hint),
                    _ => None,
                };
                let ground = (art != AlbumArt::Off).then_some(art == AlbumArt::Background);
                assert_eq!(behind, ground);
                let marker = sheet.find("marker").unwrap().rect;
                let card = sheet.find("b card").unwrap().rect;
                assert!(marker.y > card.y && marker.bottom() < card.bottom() && marker.x > card.x);
                assert_eq!(sheet.find("b show").unwrap().whole(), card);
                // The times are clear of the buttons between them, also of a long one.
                let at = |id: &str| sheet.find(id).unwrap().rect;
                assert!(
                    at("b now").end() <= at("b previous").x && at("b next").end() <= at("b end").x
                );
                // Everything's on its card.
                for part in sheet.parts.iter().filter(|part| part.id.starts_with("b ")) {
                    let whole = part.whole();
                    assert!(
                        whole.y >= card.y && whole.bottom() <= card.bottom() + 0.01,
                        "{art:?} {}",
                        part.id
                    );
                }
            }
        }
        // A single one has nothing to choose, and nothing marks it.
        let one = players(&["b"]).sheet(style(AlbumArt::Small), Some("b"), 100 * SECOND);
        assert!(one.find("b show").is_none() && one.find("marker").is_none());
        assert_eq!(
            one.find("b title").unwrap().name,
            "Song of b, Someone, An album"
        );
        assert_eq!(
            one.find("b position").unwrap().slide().unwrap().said,
            "1:00 of 3:20"
        );
        assert_eq!(one.find("b play").unwrap().name, "Pause: Song of b");
        assert_eq!(
            ["b play", "b next", "b position"].map(|id| one.find(id).unwrap().tip()),
            [Some("Pause"), Some("Next"), None]
        );
        let none = Players::default().sheet(style(AlbumArt::Off), None, 0);
        assert_eq!(none.find("nothing").unwrap().name, "Nothing is playing");
    }
}
