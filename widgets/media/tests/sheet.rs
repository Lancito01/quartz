use crate::widgets::media::code::sheet::{AlbumArt, Player, Players, Progress, Style};
use quartz_widget::{Timeline, flyout::Look};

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
